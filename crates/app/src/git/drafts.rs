//! Borradores de commit, uno por proyecto: el campo libre y el asistente
//! conservan lo escrito al cambiar de proyecto o cerrar el modal, y un
//! commit solo vacía el del proyecto en el que se hizo.

use axf_git::Group;
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{App, AppContext as _, Context, Entity, Window};
use axf_workspace::ProjectId;

use super::commit_wizard::{CommitContext, CommitWizard, CommitWizardEvent};
use super::{GitEvent, GitView};

/// Clave de la orden de commit en las ocupadas.
pub(super) const COMMIT: &str = "commit";

/// Lo que se está escribiendo en un proyecto.
#[derive(Clone)]
pub(super) struct CommitDraft {
    /// Campo libre (`conventional_commits = false`).
    pub(super) message: Entity<InputState>,
    /// Asistente (Conventional Commits).
    pub(super) wizard: Entity<CommitWizard>,
}

impl GitView {
    /// `true` si el commit se escribe con el asistente.
    pub(super) fn conventional(&self, cx: &App) -> bool {
        self.model.read(cx).config.git.conventional_commits
    }

    /// Borrador del proyecto actual, si ya existe.
    pub(super) fn draft(&self) -> Option<&CommitDraft> {
        self.drafts.get(&self.project?)
    }

    /// Borrador del proyecto actual; se crea la primera vez (necesita
    /// ventana).
    pub(super) fn ensure_draft(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<CommitDraft> {
        let project = self.project?;
        if let Some(draft) = self.drafts.get(&project) {
            return Some(draft.clone());
        }
        let message = cx.new(|cx| InputState::new(window, cx).placeholder("Mensaje del commit"));
        cx.subscribe_in(&message, window, move |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.commit_message(project, window, cx);
            }
        })
        .detach();
        let wizard = cx.new(|cx| CommitWizard::new(window, cx));
        cx.subscribe_in(
            &wizard,
            window,
            move |this, _, event, window, cx| match event {
                CommitWizardEvent::Submit(message) => {
                    this.submit(project, message.clone(), window, cx)
                }
                // El modal lo cierra la ventana.
                CommitWizardEvent::Dismiss => {}
            },
        )
        .detach();
        let draft = CommitDraft { message, wizard };
        self.drafts.insert(project, draft.clone());
        self.push_commit_context(cx);
        Some(draft)
    }

    /// Enfoca el campo del mensaje de commit o, con el asistente, lo abre
    /// en un modal.
    pub(crate) fn focus_commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(draft) = self.ensure_draft(window, cx) else {
            return;
        };
        if self.conventional(cx) {
            cx.emit(GitEvent::OpenCommit(draft.wizard));
        } else {
            draft
                .message
                .update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    /// `true` si el campo libre tiene texto (con el asistente, siempre
    /// `false`: `git.commit` abre el modal y se confirma dentro).
    pub(crate) fn has_message(&self, cx: &App) -> bool {
        !self.conventional(cx)
            && self
                .draft()
                .is_some_and(|draft| !draft.message.read(cx).value().trim().is_empty())
    }

    /// Confirma lo preparado con el texto del campo libre.
    pub(crate) fn commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(project) = self.project {
            self.commit_message(project, window, cx);
        }
    }

    fn commit_message(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(draft) = self.drafts.get(&project) else {
            return;
        };
        let message = draft.message.read(cx).value().trim().to_owned();
        if message.is_empty() {
            self.model.update(cx, |model, cx| {
                model.notify_info("Escribe el mensaje del commit", None, None, cx)
            });
            return;
        }
        self.submit(project, message, window, cx);
    }

    /// `git commit` con `message` en `project`. Si sale bien, vacía su
    /// borrador y cierra el modal.
    fn submit(
        &mut self,
        project: ProjectId,
        message: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_busy(project, COMMIT) {
            return;
        }
        if self.staged_in(project, cx) == 0 {
            self.model.update(cx, |model, cx| {
                model.notify_info(
                    "No hay cambios preparados",
                    Some("Prepara archivos con Espacio o «Preparar todo».".to_owned()),
                    None,
                    cx,
                )
            });
            return;
        }
        let sent = message.clone();
        let Some(task) = self
            .model
            .update(cx, |model, cx| model.git_commit(project, message, cx))
        else {
            return;
        };
        self.busy.insert((project, COMMIT.to_owned()));
        self.push_commit_context(cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let ok = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy.remove(&(project, COMMIT.to_owned()));
                if ok && let Some(draft) = this.drafts.get(&project).cloned() {
                    // Lo escrito mientras tanto es del próximo commit.
                    draft.message.update(cx, |input, cx| {
                        if input.value().trim() == sent {
                            input.set_value("", window, cx);
                        }
                    });
                    draft
                        .wizard
                        .update(cx, |wizard, cx| wizard.finish(&sent, window, cx));
                }
                this.push_commit_context(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Archivos preparados en `project`.
    fn staged_in(&self, project: ProjectId, cx: &App) -> usize {
        self.model
            .read(cx)
            .git(project)
            .and_then(|state| state.status.as_ref())
            .map_or(0, |status| {
                status
                    .files
                    .iter()
                    .filter(|file| file.groups().contains(&Group::Staged))
                    .count()
            })
    }

    /// Archivos preparados en el proyecto actual.
    pub(super) fn staged_count(&self, cx: &App) -> usize {
        self.project
            .map_or(0, |project| self.staged_in(project, cx))
    }

    /// Cuenta a cada asistente lo que hay preparado, la rama y si se está
    /// confirmando.
    pub(super) fn push_commit_context(&self, cx: &mut Context<'_, Self>) {
        for (project, draft) in &self.drafts {
            let context = CommitContext {
                staged: self.staged_in(*project, cx),
                branch: self
                    .model
                    .read(cx)
                    .git(*project)
                    .and_then(|state| state.status.as_ref())
                    .map(|status| status.branch.display())
                    .unwrap_or_default(),
                busy: self.is_busy(*project, COMMIT),
            };
            draft
                .wizard
                .update(cx, |wizard, cx| wizard.set_context(context, cx));
        }
    }
}
