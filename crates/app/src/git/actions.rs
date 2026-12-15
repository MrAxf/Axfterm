//! Acciones sobre un archivo o un grupo: las comparten el menú, los botones
//! de cada fila y los atajos de la sección.

use axf_git::{FileStatus, Group, Remote, ops};
use axf_ui::gpui::{Context, Task, Window};

use super::rows::{self, Row};
use super::{Confirm, GitView};
use crate::model::BranchChoice;

/// Acción de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    /// Diff en una pestaña nueva.
    OpenDiff,
    /// Preparar (en conflictos: marcar como resuelto).
    Stage,
    /// Quitar del índice.
    Unstage,
    /// Preparar o quitar según el grupo.
    ToggleStage,
    /// Pide confirmación y descarta (o borra si no tiene seguimiento).
    Discard,
    /// Abre el archivo con la regla o el editor.
    OpenFile,
    /// Lo revela en el explorador.
    Reveal,
    /// Copia la ruta relativa al repo.
    CopyPath,
}

impl RowAction {
    /// La acción tiene sentido en `group`.
    pub(crate) fn applies(self, group: Group) -> bool {
        match self {
            Self::Stage => matches!(group, Group::Changes | Group::Untracked | Group::Conflicts),
            Self::Unstage => group == Group::Staged,
            Self::Discard => matches!(group, Group::Changes | Group::Untracked),
            Self::OpenDiff | Self::ToggleStage | Self::OpenFile | Self::Reveal | Self::CopyPath => {
                true
            }
        }
    }
}

/// Texto corto de un conjunto de archivos.
fn describe(files: &[&FileStatus]) -> String {
    match files {
        [file] => file.path.trim_end_matches('/').to_owned(),
        files => format!("{} archivos", files.len()),
    }
}

impl GitView {
    /// Ejecuta `action` sobre `row`.
    pub(crate) fn run(
        &mut self,
        row: Row,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (Some(project), Some(status)) = (self.project, self.status.clone()) else {
            return;
        };
        let group = row.group();
        let action = match action {
            RowAction::ToggleStage if group == Group::Staged => RowAction::Unstage,
            RowAction::ToggleStage => RowAction::Stage,
            action => action,
        };
        if !action.applies(group) {
            return;
        }
        let files: Vec<&FileStatus> = match row {
            Row::File { index, .. } => status.files.get(index).into_iter().collect(),
            Row::Group { group, .. } => {
                rows::files_in(&status, group, self.filter.as_ref()).collect()
            }
            Row::Dir { group, dir, .. } => {
                let path = self.dir_path(dir).unwrap_or_default();
                rows::files_under(&status, group, path, self.filter.as_ref()).collect()
            }
        };
        // Carpeta: revelar y copiar usan su ruta, no la de un archivo.
        let dir = match row {
            Row::Dir { dir, .. } => self.dir_path(dir).map(str::to_owned),
            Row::Group { .. } | Row::File { .. } => None,
        };
        let Some(first) = files.first() else {
            return;
        };
        let paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
        let key = row.key(&status, &self.dirs);
        match action {
            RowAction::OpenDiff => {
                if let Row::File { .. } = row {
                    let file = (*first).clone();
                    self.model.update(cx, |model, cx| {
                        model.open_git_diff(project, &file, group, window, cx)
                    });
                }
            }
            RowAction::Stage => {
                let what = format!("No se pudo preparar {}", describe(&files));
                let task = self.model.update(cx, |model, cx| {
                    model.run_git_op(project, ops::stage(&paths), what, cx)
                });
                self.track(key, task, cx);
            }
            RowAction::Unstage => {
                let initial = status.branch.oid.is_none();
                let what = format!("No se pudo quitar {} del índice", describe(&files));
                let task = self.model.update(cx, |model, cx| {
                    model.run_git_op(project, ops::unstage(&paths, initial), what, cx)
                });
                self.track(key, task, cx);
            }
            RowAction::Discard => {
                let (untracked, tracked): (Vec<&FileStatus>, Vec<&FileStatus>) = files
                    .iter()
                    .partition(|file| file.kind == axf_git::StatusKind::Untracked);
                self.confirm = Some(Confirm {
                    tracked: tracked.iter().map(|file| file.path.clone()).collect(),
                    untracked: untracked.iter().map(|file| file.path.clone()).collect(),
                    label: describe(&files),
                });
                cx.notify();
            }
            RowAction::OpenFile | RowAction::Reveal => {
                let rel = self.project_rel(project, dir.as_deref().unwrap_or(&first.path), cx);
                self.model.update(cx, |model, cx| match rel {
                    Some(rel) if action == RowAction::OpenFile && dir.is_none() => {
                        model.open_file(project, &rel, window, cx)
                    }
                    Some(rel) => model.reveal_in_dock(project, rel, cx),
                    None => model.notify_info(
                        "El archivo está fuera de la carpeta del proyecto",
                        None,
                        None,
                        cx,
                    ),
                });
            }
            RowAction::CopyPath => {
                let path = dir.unwrap_or_else(|| first.path.trim_end_matches('/').to_owned());
                self.model.update(cx, |model, cx| model.copy_text(path, cx));
            }
            RowAction::ToggleStage => {}
        }
    }

    /// Ruta relativa al proyecto de una ruta relativa al repo.
    fn project_rel(
        &self,
        project: axf_workspace::ProjectId,
        path: &str,
        cx: &Context<'_, Self>,
    ) -> Option<String> {
        let info = self.model.read(cx).git(project)?.info.clone()?;
        info.project_rel(path.trim_end_matches('/'))
            .map(str::to_owned)
    }

    /// Marca `key` como ocupada mientras corre `task`.
    fn track(&mut self, key: String, task: Option<Task<()>>, cx: &mut Context<'_, Self>) {
        let Some(task) = task else {
            return;
        };
        self.busy.insert(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |this, cx| {
                this.busy.remove(&key);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// `git add -A`.
    pub(crate) fn stage_all(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let task = self.model.update(cx, |model, cx| {
            model.run_git_op(
                project,
                ops::stage_all(),
                "No se pudo preparar todo".to_owned(),
                cx,
            )
        });
        self.track("stage-all".to_owned(), task, cx);
    }

    /// Diff del archivo seleccionado.
    pub(crate) fn open_diff(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some((_, row @ Row::File { .. })) = self.cursor_row() {
            self.run(row, RowAction::OpenDiff, window, cx);
        }
    }

    /// `git push|pull|fetch` en una pestaña nueva.
    pub(crate) fn remote(
        &mut self,
        remote: Remote,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        self.model.update(cx, |model, cx| {
            model.run_git_remote(project, remote, window, cx)
        });
    }

    /// Confirma lo preparado: con el asistente, desde su paso actual; con
    /// el campo libre, con su texto.
    pub(crate) fn commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.conventional(cx) {
            if let Some(wizard) = self.wizard.clone() {
                wizard.update(cx, |wizard, cx| wizard.confirm(window, cx));
            }
            return;
        }
        let Some(input) = self.message.clone() else {
            return;
        };
        let message = input.read(cx).value().trim().to_owned();
        if message.is_empty() {
            self.model.update(cx, |model, cx| {
                model.notify_info("Escribe el mensaje del commit", None, None, cx)
            });
            return;
        }
        self.submit(message, cx);
    }

    /// `git commit` con `message`. Si sale bien, vacía el campo o reinicia
    /// el asistente en el próximo pintado.
    pub(super) fn submit(&mut self, message: String, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        if self.busy.contains("commit") {
            return;
        }
        if !self.has_staged() {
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
        let Some(task) = self
            .model
            .update(cx, |model, cx| model.git_commit(project, message, cx))
        else {
            return;
        };
        self.busy.insert("commit".to_owned());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let ok = task.await;
            this.update(cx, |this, cx| {
                this.busy.remove("commit");
                if ok {
                    this.clear_message = true;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Sincroniza la rama con el remoto en segundo plano.
    pub(crate) fn sync_remote(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let task = self
            .model
            .update(cx, |model, cx| model.git_sync(project, cx));
        self.track("sync".to_owned(), task, cx);
    }

    /// Cambia de rama (o la crea) en segundo plano.
    pub(super) fn switch_branch(&mut self, choice: BranchChoice, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let task = self
            .model
            .update(cx, |model, cx| model.git_switch_branch(project, choice, cx))
            .map(|task| {
                cx.spawn(async move |_, _| {
                    task.await;
                })
            });
        self.track("branch".to_owned(), task, cx);
    }

    /// `true` si hay algo en el índice.
    pub(super) fn has_staged(&self) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status
                .files
                .iter()
                .any(|file| file.groups().contains(&Group::Staged))
        })
    }

    /// Acepta la confirmación abierta: descarta en segundo plano.
    pub(super) fn accept_confirm(&mut self, cx: &mut Context<'_, Self>) {
        let (Some(confirm), Some(project)) = (self.confirm.take(), self.project) else {
            return;
        };
        let what = format!("No se pudo descartar {}", confirm.label);
        let mut tasks = Vec::new();
        self.model.update(cx, |model, cx| {
            if !confirm.tracked.is_empty() {
                tasks.extend(model.run_git_op(
                    project,
                    ops::discard_tracked(&confirm.tracked),
                    what.clone(),
                    cx,
                ));
            }
            if !confirm.untracked.is_empty() {
                tasks.extend(model.run_git_op(
                    project,
                    ops::discard_untracked(&confirm.untracked),
                    what,
                    cx,
                ));
            }
        });
        for (index, task) in tasks.into_iter().enumerate() {
            self.track(format!("discard-{index}"), Some(task), cx);
        }
        cx.notify();
    }

    /// Cancela la confirmación abierta.
    pub(super) fn cancel_confirm(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_follow_the_group() {
        assert!(RowAction::Stage.applies(Group::Changes));
        assert!(RowAction::Stage.applies(Group::Conflicts));
        assert!(!RowAction::Stage.applies(Group::Staged));
        assert!(RowAction::Unstage.applies(Group::Staged));
        assert!(!RowAction::Discard.applies(Group::Staged));
        assert!(!RowAction::Discard.applies(Group::Conflicts));
        assert!(RowAction::Discard.applies(Group::Untracked));
    }
}
