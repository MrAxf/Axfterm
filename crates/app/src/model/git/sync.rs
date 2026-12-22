//! Sincronización con el remoto (`fetch`, `pull`, `push`) y cambio de rama,
//! en segundo plano: sin pestaña, con un aviso al acabar.

use axf_git::{BranchRef, GitError, SyncError, branches, ops, sync};
use axf_ui::gpui::{Context, Task};
use axf_workspace::ProjectId;

use crate::model::AppModel;

/// Qué hacer al elegir en el selector de ramas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BranchChoice {
    /// Cambiar a una rama local.
    Switch(String),
    /// Crear la rama local que sigue a una remota (`origin/x`).
    Track(String),
    /// Crear una rama desde `HEAD`.
    Create(String),
}

impl BranchChoice {
    /// Argv de la orden y texto del aviso de éxito y de error.
    fn plan(&self) -> (Vec<String>, String, String) {
        match self {
            Self::Switch(name) => (
                ops::switch(name),
                format!("Rama «{name}»"),
                format!("No se pudo cambiar a «{name}»"),
            ),
            Self::Track(remote) => (
                ops::switch_track(remote),
                format!("Rama local que sigue a «{remote}»"),
                format!("No se pudo crear la rama de «{remote}»"),
            ),
            Self::Create(name) => (
                ops::create_branch(name),
                format!("Rama «{name}» creada"),
                format!("No se pudo crear «{name}»"),
            ),
        }
    }
}

/// Texto del aviso de una sincronización fallida.
fn sync_warning(error: &SyncError) -> String {
    match &error.error {
        GitError::Auth(_) => format!(
            "{}: {}. Usa Pull o Push en pestaña para introducir credenciales.",
            error.step.label(),
            error.error
        ),
        other => format!("{}: {other}", error.step.label()),
    }
}

impl AppModel {
    /// `true` si el proyecto se está sincronizando.
    pub(crate) fn git_syncing(&self, project: ProjectId) -> bool {
        self.git.syncing.contains(&project)
    }

    /// Sincroniza la rama actual con el remoto en segundo plano. `None` si
    /// git está desactivado o ya hay una sincronización en curso.
    pub(crate) fn git_sync(
        &mut self,
        project: ProjectId,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<()>> {
        let repo = self.git_repo(project)?;
        if !self.git.syncing.insert(project) {
            return None;
        }
        cx.notify();
        Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { sync::run(&repo) })
                .await;
            this.update(cx, |model, cx| {
                model.git.syncing.remove(&project);
                match result {
                    Ok(outcome) => model.notify_success(outcome.summary(), None, cx),
                    Err(error) => model.notify_warning(sync_warning(&error), cx),
                }
                model.refresh_git_history(project, cx);
            })
            .ok();
        }))
    }

    /// Ramas locales y remotas del proyecto, en segundo plano.
    pub(crate) fn git_branches(
        &self,
        project: ProjectId,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<Result<Vec<BranchRef>, GitError>>> {
        let repo = self.git_repo(project)?;
        Some(
            cx.background_executor()
                .spawn(async move { branches::list(&repo, axf_git::cli::QUERY_TIMEOUT) }),
        )
    }

    /// Cambia de rama (o la crea) en segundo plano. Devuelve si salió bien.
    pub(crate) fn git_switch_branch(
        &mut self,
        project: ProjectId,
        choice: BranchChoice,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<bool>> {
        let repo = self.git_repo(project)?;
        let (args, done, failed) = choice.plan();
        Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ops::run(&repo, &args) })
                .await;
            this.update(cx, |model, cx| {
                let ok = match result {
                    Ok(()) => {
                        model.notify_success(done, None, cx);
                        true
                    }
                    Err(error) => {
                        model.notify_warning(format!("{failed}: {error}"), cx);
                        false
                    }
                };
                model.refresh_git_history(project, cx);
                ok
            })
            .unwrap_or(false)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::SyncStep;

    #[test]
    fn choices_map_to_switch() {
        assert_eq!(
            BranchChoice::Track("origin/x".into()).plan().0,
            ["switch", "--track", "origin/x"]
        );
        assert_eq!(
            BranchChoice::Create("y".into()).plan().0,
            ["switch", "-c", "y"]
        );
    }

    #[test]
    fn auth_failures_suggest_the_tab() {
        let error = SyncError {
            step: SyncStep::Push,
            error: GitError::Auth("denied".into()),
        };
        assert!(sync_warning(&error).contains("en pestaña"));
    }
}
