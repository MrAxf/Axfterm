//! Órdenes git: en una pestaña nueva (diff, push, pull, fetch) o en segundo
//! plano (preparar, quitar, descartar, commit).

use axf_core::DropPathStyle;
use axf_git::{FileStatus, GitError, Group, Remote, ops};
use axf_ui::gpui::{Context, Task, Window};
use axf_workspace::{ProjectId, TabId};

use crate::model::AppModel;

impl AppModel {
    /// Abre una pestaña del proyecto (en su raíz) y escribe `git args…`.
    pub(crate) fn run_git_command(
        &mut self,
        project: ProjectId,
        title: String,
        args: &[String],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let repo = self.git_repo(project)?;
        let tab = self.new_tab_in(Some(project), None, None, None, window, cx)?;
        let tab_info = self.workspace.tab(tab)?.clone();
        // Comillas del shell del perfil: simples en bash/zsh (y en WSL),
        // dobles en pwsh/cmd.
        let style = self
            .config
            .profile(&tab_info.profile_id)
            .and_then(|profile| profile.command_line().ok())
            .map(|line| DropPathStyle::for_program(&line.program))
            .unwrap_or_default();
        let posix = !repo.is_local() || style != DropPathStyle::Windows;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.workspace.set_tab_title(tab, title);
        self.queue_launch_line(tab_info.terminal_id, repo.line(&args, posix), cx);
        self.changed(cx);
        Some(tab)
    }

    /// Revela `rel` (relativa a la raíz del proyecto) en el explorador.
    pub(crate) fn reveal_in_dock(
        &mut self,
        project: ProjectId,
        rel: String,
        cx: &mut Context<'_, Self>,
    ) {
        self.pending_reveal = Some((project, rel));
        cx.emit(crate::model::ModelEvent::RevealPending);
    }

    /// Diff de un archivo en una pestaña nueva.
    pub(crate) fn open_git_diff(
        &mut self,
        project: ProjectId,
        file: &FileStatus,
        group: Group,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(info) = self.git(project).and_then(|state| state.info.clone()) else {
            return;
        };
        let args = ops::diff_args(file, group, &info, &self.config.git.pager);
        self.run_git_command(
            project,
            format!("diff · {}", file.name()),
            &args,
            window,
            cx,
        );
    }

    /// `git push|pull|fetch` en una pestaña nueva, para ver la salida y los
    /// prompts de credenciales.
    pub(crate) fn run_git_remote(
        &mut self,
        project: ProjectId,
        remote: Remote,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.run_git_command(
            project,
            remote.title().to_owned(),
            &ops::remote_args(remote),
            window,
            cx,
        );
    }

    /// Orden rápida en segundo plano (`args` de `axf_git::ops`). Al acabar
    /// relee el estado; si falla, avisa con `what` y el motivo.
    pub(crate) fn run_git_op(
        &mut self,
        project: ProjectId,
        args: Vec<String>,
        what: String,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<()>> {
        let repo = self.git_repo(project)?;
        Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ops::run(&repo, &args) })
                .await;
            this.update(cx, |model, cx| {
                if let Err(error) = result {
                    model.notify_warning(git_error(&what, &error), cx);
                }
                model.refresh_git(project, cx);
            })
            .ok();
        }))
    }

    /// `git commit` con `message`. Devuelve si se confirmó.
    pub(crate) fn git_commit(
        &mut self,
        project: ProjectId,
        message: String,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<bool>> {
        let repo = self.git_repo(project)?;
        Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ops::commit(&repo, &message, axf_git::cli::ACTION_TIMEOUT) })
                .await;
            this.update(cx, |model, cx| {
                let ok = match result {
                    Ok(()) => {
                        model.notify_info("Commit creado", None, None, cx);
                        true
                    }
                    Err(error) => {
                        model.notify_warning(git_error("No se pudo confirmar", &error), cx);
                        false
                    }
                };
                model.refresh_git(project, cx);
                ok
            })
            .unwrap_or(false)
        }))
    }
}

/// Aviso de una orden fallida.
fn git_error(what: &str, error: &GitError) -> String {
    format!("{what}: {error}")
}
