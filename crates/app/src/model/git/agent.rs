//! «¿Qué ha tocado el agente?».
//!
//! Cuando un agente de una pestaña empieza a trabajar (lanzado desde
//! Axfterm o detectado) se toma una foto del repo de su proyecto
//! (`axf_git::snapshot`). Cada vez que deja de trabajar se calcula lo tocado
//! desde la foto, que se conserva mientras el agente siga vivo: la tarjeta
//! acumula toda la sesión. La foto no se guarda en la sesión.

use std::collections::{HashMap, HashSet};

use axf_agents::AgentState;
use axf_git::cli::{COLD_TIMEOUT, QUERY_TIMEOUT};
use axf_git::{Baseline, LineStat, RepoInfo, Touched, snapshot};
use axf_ui::gpui::Context;
use axf_workspace::{ProjectId, TabId};

use crate::model::AppModel;

/// Lo que tocó el agente de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentChanges {
    pub(crate) project: ProjectId,
    pub(crate) info: RepoInfo,
    pub(crate) touched: Touched,
}

impl AgentChanges {
    /// Total de líneas.
    pub(crate) fn total(&self) -> LineStat {
        self.touched.total()
    }

    /// Archivos tocados.
    pub(crate) fn files(&self) -> usize {
        self.touched.files.len()
    }
}

/// Foto de una pestaña.
#[derive(Debug)]
enum Photo {
    /// Tomándose.
    Capturing,
    /// Lista.
    Ready(Box<Baseline>),
    /// No se pudo (no es un repo): no se reintenta en esta sesión de agente.
    Failed,
}

#[derive(Debug)]
struct TabPhoto {
    project: ProjectId,
    photo: Photo,
    /// El agente trabajaba en la última reconciliación.
    active: bool,
}

/// Fotos y resultados por pestaña.
#[derive(Debug, Default)]
pub(super) struct AgentTracker {
    photos: HashMap<TabId, TabPhoto>,
    changes: HashMap<TabId, AgentChanges>,
}

/// `true` si el estado cuenta como «trabajando».
fn is_active(state: Option<AgentState>) -> bool {
    matches!(
        state,
        Some(AgentState::Working | AgentState::NeedsAttention)
    )
}

impl AppModel {
    /// Lo que tocó el agente de `tab`, si se sabe y no está vacío.
    pub(crate) fn agent_changes(&self, tab: TabId) -> Option<&AgentChanges> {
        self.git
            .agents
            .changes
            .get(&tab)
            .filter(|changes| !changes.touched.is_empty())
    }

    /// Studio: lo que «tocó» el agente sembrado de `tab`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_agent_changes(
        &mut self,
        tab: TabId,
        project: ProjectId,
        root: &std::path::Path,
    ) {
        let top = root.to_string_lossy().replace('\\', "/");
        let stat = |added, removed| Some(LineStat { added, removed });
        self.git.agents.changes.insert(
            tab,
            AgentChanges {
                project,
                info: RepoInfo {
                    git_dir: format!("{top}/.git"),
                    top,
                    prefix: String::new(),
                },
                touched: Touched {
                    files: vec![
                        ("docs/notas.md".into(), stat(3, 0)),
                        ("src/lib.rs".into(), stat(6, 1)),
                    ],
                },
            },
        );
    }

    /// Pide a la ventana abrir el panel Git filtrado a lo que tocó el agente.
    pub(crate) fn show_agent_changes(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        if self.agent_changes(tab).is_some() {
            cx.emit(crate::model::ModelEvent::ShowAgentChanges(tab));
        }
    }

    /// Sigue el estado del agente de `tab` tras cada reconciliación.
    pub(in crate::model) fn track_agent_git(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        let state = self.agents.state(tab);
        let active = is_active(state);
        let alive = state.is_some_and(|state| state != AgentState::Stopped);
        let tracker = &mut self.git.agents;
        match tracker.photos.get_mut(&tab) {
            None if active => {
                let Some(project) = self.workspace.tab(tab).map(|tab| tab.project_id) else {
                    return;
                };
                let Some(repo) = self.git_repo(project) else {
                    return;
                };
                self.git.agents.photos.insert(
                    tab,
                    TabPhoto {
                        project,
                        photo: Photo::Capturing,
                        active: true,
                    },
                );
                let timeout = if repo.is_local() {
                    QUERY_TIMEOUT
                } else {
                    COLD_TIMEOUT
                };
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { snapshot::capture(&repo, timeout) })
                        .await;
                    this.update(cx, |model, _| {
                        if let Some(entry) = model.git.agents.photos.get_mut(&tab) {
                            entry.photo = match result {
                                Ok(baseline) => Photo::Ready(Box::new(baseline)),
                                Err(error) => {
                                    tracing::debug!("sin foto git del agente: {error}");
                                    Photo::Failed
                                }
                            };
                        }
                    })
                    .ok();
                })
                .detach();
            }
            None => {}
            Some(entry) => {
                let stopped = entry.active && !active;
                entry.active = active;
                let baseline = match (&entry.photo, stopped) {
                    (Photo::Ready(baseline), true) => Some((entry.project, baseline.clone())),
                    _ => None,
                };
                if !alive {
                    tracker.photos.remove(&tab);
                }
                if let Some((project, baseline)) = baseline {
                    self.compute_agent_changes(tab, project, *baseline, cx);
                }
            }
        }
    }

    /// Calcula lo tocado desde `baseline` en segundo plano.
    fn compute_agent_changes(
        &mut self,
        tab: TabId,
        project: ProjectId,
        baseline: Baseline,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(repo) = self.git_repo(project) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let info = baseline.info.clone();
            let result = cx
                .background_executor()
                .spawn(async move { snapshot::touched(&repo, &baseline, QUERY_TIMEOUT) })
                .await;
            this.update(cx, |model, cx| match result {
                Ok(touched) => {
                    let changes = AgentChanges {
                        project,
                        info,
                        touched,
                    };
                    if model.git.agents.changes.get(&tab) != Some(&changes) {
                        model.git.agents.changes.insert(tab, changes);
                        cx.notify();
                    }
                }
                Err(error) => tracing::debug!("no se pudo calcular lo tocado: {error}"),
            })
            .ok();
        })
        .detach();
    }

    /// Olvida fotos y resultados de pestañas cerradas.
    pub(super) fn prune_agent_git(&mut self) {
        let live: HashSet<TabId> = self.workspace.tabs().map(|(id, _)| id).collect();
        self.git.agents.photos.retain(|tab, _| live.contains(tab));
        self.git.agents.changes.retain(|tab, _| live.contains(tab));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_and_attention_count_as_active() {
        assert!(is_active(Some(AgentState::Working)));
        assert!(is_active(Some(AgentState::NeedsAttention)));
        assert!(!is_active(Some(AgentState::Idle)));
        assert!(!is_active(Some(AgentState::Finished)));
        assert!(!is_active(None));
    }
}
