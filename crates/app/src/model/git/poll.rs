//! Lectura del estado de cada proyecto: bucle de sondeo y watcher.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axf_git::cli::{COLD_TIMEOUT, QUERY_TIMEOUT};
use axf_git::{GitError, Repo, RepoInfo, Status, discover, status};
use axf_ui::gpui::Context;
use axf_workspace::ProjectId;

use super::GitLoad;
use crate::model::{AppModel, ModelEvent};

/// Respaldo del watcher en proyectos locales.
const LOCAL_FALLBACK: Duration = Duration::from_secs(30);
/// Ritmo de un proyecto WSL que no es el actual.
const WSL_BACKGROUND: Duration = Duration::from_secs(60);
/// Espera máxima con git fallando (y la de «no es un repo»).
const MAX_BACKOFF: Duration = Duration::from_secs(60);

type Read = Result<(Option<RepoInfo>, Status), GitError>;

/// Lee la ubicación (si hace falta) y el estado. Bloquea.
fn read(repo: &Repo, need_info: bool, timeout: Duration) -> Read {
    let info = if need_info {
        Some(discover::discover(repo, timeout)?)
    } else {
        None
    };
    let status = status::read(repo, timeout)?;
    Ok((info, status))
}

impl AppModel {
    /// (Re)arranca la lectura del proyecto: lee ya y luego al ritmo que
    /// toque (o cuando avise el watcher).
    pub(super) fn start_git_poll(&mut self, project: ProjectId, cx: &mut Context<'_, Self>) {
        let current = self.workspace.current_project() == Some(project);
        let Some(state) = self.git.projects.get_mut(&project) else {
            return;
        };
        state.generation = state.generation.wrapping_add(1);
        state.current = current;
        let generation = state.generation;
        let repo = state.repo.clone();
        let mut need_info = state.info.is_none();
        state.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let query = repo.clone();
                let timeout = if need_info && !query.is_local() {
                    COLD_TIMEOUT
                } else {
                    QUERY_TIMEOUT
                };
                let result = cx
                    .background_executor()
                    .spawn(async move { read(&query, need_info, timeout) })
                    .await;
                let next = this.update(cx, |model, cx| {
                    model.apply_git(project, generation, result, cx)
                });
                let Ok(Some((wait, info_missing))) = next else {
                    break;
                };
                need_info = info_missing;
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Aplica una lectura. Devuelve la espera hasta la siguiente y si falta
    /// la ubicación del repo; `None` detiene el bucle (otra generación).
    fn apply_git(
        &mut self,
        project: ProjectId,
        generation: u64,
        result: Read,
        cx: &mut Context<'_, Self>,
    ) -> Option<(Duration, bool)> {
        let refresh = Duration::from_millis(self.config.git.refresh_ms);
        let state = self.git.projects.get_mut(&project)?;
        if state.generation != generation {
            return None;
        }
        // Un corte puntual no borra lo que ya se sabe: se reintenta.
        if matches!(result, Err(GitError::Timeout)) && state.status.is_some() {
            state.backoff = (state.backoff * 2).clamp(refresh, MAX_BACKOFF);
            return Some((state.backoff, state.info.is_none()));
        }
        let mut changed = false;
        let mut status_changed = false;
        let mut read = None;
        let mut watch = None;
        let wait = match result {
            Ok((info, status)) => {
                if let Some(info) = info {
                    if state.repo.is_local() && state.watcher.is_none() {
                        watch = Some(info.clone());
                    }
                    changed |= state.info.as_ref() != Some(&info);
                    state.info = Some(info);
                }
                if state.load != GitLoad::Ready {
                    state.load = GitLoad::Ready;
                    changed = true;
                }
                state.backoff = Duration::ZERO;
                if state.status.as_deref() != Some(&status) {
                    let prefix = state
                        .info
                        .as_ref()
                        .map(|info| info.prefix.clone())
                        .unwrap_or_default();
                    state.decorations = Arc::new(status.decorations().rebase(&prefix));
                    state.status = Some(Arc::new(status));
                    state.revision = state.revision.wrapping_add(1);
                    changed = true;
                    status_changed = true;
                }
                read = Some(state.repo.is_local());
                match (&state.repo, state.current) {
                    (Repo::Local { .. }, _) => LOCAL_FALLBACK,
                    (Repo::Wsl { .. }, true) => refresh,
                    (Repo::Wsl { .. }, false) => WSL_BACKGROUND,
                }
            }
            Err(error) => {
                if state.load != GitLoad::Unavailable(error.clone()) {
                    tracing::debug!("git no disponible en el proyecto {project:?}: {error}");
                    state.load = GitLoad::Unavailable(error.clone());
                    state.status = None;
                    state.decorations = Arc::default();
                    state.info = None;
                    state.watcher = None;
                    state.revision = state.revision.wrapping_add(1);
                    changed = true;
                }
                state.backoff = if error.is_permanent() {
                    MAX_BACKOFF
                } else {
                    (state.backoff * 2).clamp(refresh, MAX_BACKOFF)
                };
                state.backoff
            }
        };
        let info_missing = state.info.is_none();
        if let Some(info) = watch {
            self.start_git_watcher(project, info, cx);
        }
        if changed {
            cx.notify();
        }
        if let Some(local) = read {
            // Un archivo que ya estaba modificado puede haber cambiado más.
            cx.emit(ModelEvent::GitRead(project));
            self.agent_git_read(project, status_changed, local, cx);
        }
        Some((wait, info_missing))
    }

    /// Vigila el repo local del proyecto: cada ráfaga de cambios relee.
    fn start_git_watcher(
        &mut self,
        project: ProjectId,
        info: RepoInfo,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(state) = self.git.projects.get_mut(&project) else {
            return;
        };
        state.watcher = Some(cx.spawn(async move |this, cx| {
            let top = PathBuf::from(&info.top);
            let git_dir = PathBuf::from(&info.git_dir);
            let watcher = cx
                .background_executor()
                .spawn(async move { axf_git::watch::watch(&top, &git_dir) })
                .await;
            let watcher = match watcher {
                Ok(watcher) => watcher,
                Err(error) => {
                    tracing::warn!("{error}");
                    return;
                }
            };
            while watcher.changes.recv().await.is_ok() {
                let alive = this.update(cx, |model, cx| model.start_git_poll(project, cx));
                if alive.is_err() {
                    break;
                }
            }
        }));
    }
}
