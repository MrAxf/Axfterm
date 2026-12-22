//! Git de los proyectos: estado compartido por el panel Git, el explorador
//! y la sidebar.
//!
//! Cada proyecto con `[git] enabled` tiene un [`ProjectGit`] con su rama y
//! sus decoraciones. En local, un watcher sobre `.git` y el árbol de trabajo
//! dispara la relectura (con un sondeo lento de respaldo). En WSL se sondea:
//! el proyecto actual cada `refresh_ms` y el resto cada minuto. Solo se lee
//! `status`; las líneas por archivo (`numstat`) las pide el panel cuando
//! está a la vista.
//!
//! - `poll`: bucle de lectura y watcher de cada proyecto.
//! - `agent`: «¿qué ha tocado el agente?» (foto en reposo y diferencia).
//! - `commands`: órdenes en pestaña y en segundo plano.
//! - `sync`: sincronización con el remoto y cambio de rama.

mod agent;
mod commands;
mod poll;
mod sync;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use axf_git::{Decorations, GitError, Repo, RepoInfo, Status};
use axf_ui::gpui::{Context, Task};
use axf_workspace::ProjectId;

use super::AppModel;

use agent::AgentTracker;
pub(crate) use sync::BranchChoice;

/// Cada cuánto el supervisor ajusta los proyectos vigilados.
const SUPERVISE: Duration = Duration::from_secs(1);

/// Estado de la última lectura de un proyecto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitLoad {
    /// Primera lectura en curso.
    Loading,
    /// Estado válido.
    Ready,
    /// git falló (no hay repo, no hay git…): se muestra el motivo.
    Unavailable(GitError),
}

/// Git de un proyecto.
pub(crate) struct ProjectGit {
    repo: Repo,
    pub(crate) load: GitLoad,
    /// Ubicación del repo (raíz, prefijo del proyecto, `.git`).
    pub(crate) info: Option<RepoInfo>,
    /// Último estado leído.
    pub(crate) status: Option<Arc<Status>>,
    /// Decoraciones relativas a la raíz del proyecto.
    decorations: Arc<Decorations>,
    /// Sube con cada cambio de estado: el grafo relee el historial al verlo.
    pub(crate) revision: u64,
    /// Invalida lecturas en curso.
    generation: u64,
    /// Espera con git fallando.
    backoff: Duration,
    /// Se leyó con el proyecto como actual (decide el ritmo en WSL).
    current: bool,
    poll: Option<Task<()>>,
    watcher: Option<Task<()>>,
}

impl std::fmt::Debug for ProjectGit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectGit")
            .field("repo", &self.repo)
            .field("load", &self.load)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl ProjectGit {
    fn new(repo: Repo) -> Self {
        Self {
            repo,
            load: GitLoad::Loading,
            info: None,
            status: None,
            decorations: Arc::default(),
            revision: 0,
            generation: 0,
            backoff: Duration::ZERO,
            current: false,
            poll: None,
            watcher: None,
        }
    }

    /// Repo (dónde se ejecuta git).
    pub(crate) fn repo(&self) -> &Repo {
        &self.repo
    }
}

/// Git de todos los proyectos (runtime: no se persiste).
#[derive(Debug, Default)]
pub(crate) struct GitHost {
    projects: HashMap<ProjectId, ProjectGit>,
    agents: AgentTracker,
    /// Proyectos con una sincronización en curso.
    syncing: HashSet<ProjectId>,
}

impl AppModel {
    /// Repo del proyecto (`None` si git está desactivado o el proyecto no
    /// existe).
    pub(crate) fn git_repo(&self, project: ProjectId) -> Option<Repo> {
        if !self.config.git.enabled {
            return None;
        }
        let location = self.project_location(project)?;
        Some(Repo::for_location(&location, &self.config.git.binary))
    }

    /// Estado git del proyecto, si se vigila.
    pub(crate) fn git(&self, project: ProjectId) -> Option<&ProjectGit> {
        self.git.projects.get(&project)
    }

    /// Rama del proyecto para la sidebar (`None` si está desactivado o no
    /// es un repo).
    pub(crate) fn git_branch(&self, project: ProjectId) -> Option<String> {
        if !self.config.git.sidebar_branch {
            return None;
        }
        let status = self.git(project)?.status.as_ref()?;
        Some(status.branch.display())
    }

    /// Decoraciones del proyecto (rutas relativas a su raíz), aunque el
    /// explorador no las pinte: la píldora «Cambios» y el raíl las usan.
    pub(crate) fn git_decorations(&self, project: ProjectId) -> Option<Arc<Decorations>> {
        let state = self.git(project)?;
        (state.load == GitLoad::Ready).then(|| state.decorations.clone())
    }

    /// ¿Pinta el explorador las decoraciones git?
    pub(crate) fn explorer_git_decorations(&self) -> bool {
        self.config.git.explorer_decorations
    }

    /// Relee ya el estado del proyecto.
    pub(crate) fn refresh_git(&mut self, project: ProjectId, cx: &mut Context<'_, Self>) {
        if let Some(state) = self.git.projects.get_mut(&project) {
            state.backoff = Duration::ZERO;
            state.info = None;
        }
        self.start_git_poll(project, cx);
    }

    /// Puede haber commits o ramas nuevas aunque el estado se lea igual: el
    /// grafo relee el historial.
    pub(crate) fn refresh_git_history(&mut self, project: ProjectId, cx: &mut Context<'_, Self>) {
        if let Some(state) = self.git.projects.get_mut(&project) {
            state.revision = state.revision.wrapping_add(1);
            cx.notify();
        }
        self.refresh_git(project, cx);
    }

    /// Arranca el supervisor: ajusta cada segundo qué proyectos se vigilan
    /// (altas, bajas, config y proyecto actual) sin tocar el disco.
    pub(super) fn start_git(&mut self, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                if this
                    .update(cx, |model, cx| model.supervise_git(cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(SUPERVISE).await;
            }
        })
        .detach();
    }

    fn supervise_git(&mut self, cx: &mut Context<'_, Self>) {
        let wanted: HashMap<ProjectId, Repo> = self
            .workspace
            .projects()
            .iter()
            .filter_map(|project| Some((project.id, self.git_repo(project.id)?)))
            .collect();
        let before = self.git.projects.len();
        self.git
            .projects
            .retain(|id, state| wanted.get(id) == Some(&state.repo));
        let mut changed = self.git.projects.len() != before;
        let current = self.workspace.current_project();
        for (id, repo) in wanted {
            if let std::collections::hash_map::Entry::Vacant(entry) = self.git.projects.entry(id) {
                entry.insert(ProjectGit::new(repo));
                self.start_git_poll(id, cx);
                changed = true;
                continue;
            }
            // En WSL el ritmo depende de si es el proyecto actual.
            let restart = self.git.projects.get(&id).is_some_and(|state| {
                !state.repo.is_local() && state.current != (current == Some(id))
            });
            if restart {
                self.start_git_poll(id, cx);
            }
        }
        self.prune_agent_git(cx);
        if changed {
            cx.notify();
        }
    }
}
