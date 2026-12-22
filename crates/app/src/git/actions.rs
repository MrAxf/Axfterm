//! Acciones sobre un archivo o un grupo: las comparten el menú, los botones
//! de cada fila y los atajos de la sección.

use axf_git::{FileStatus, Group, Remote, ops};
use axf_ui::gpui::{Context, Task, Window};
use axf_workspace::ProjectId;

use super::GitView;
use super::confirm::Confirm;
use super::rows::{self, Row};
use crate::model::BranchChoice;

/// Clave de «Preparar todo» en las ocupadas.
pub(super) const STAGE_ALL: &str = "stage-all";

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
            Self::Stage => matches!(group, Group::Changes | Group::Conflicts),
            Self::Unstage => group == Group::Staged,
            Self::Discard => group == Group::Changes,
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

/// Órdenes para preparar `files`, por tandas.
fn stage_steps(files: &[&FileStatus]) -> Vec<Vec<String>> {
    let paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
    ops::batches(&paths).into_iter().map(ops::stage).collect()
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
                rows::files_in(&status, group, self.path_filter()).collect()
            }
            Row::Dir { group, dir, .. } => {
                let path = self.dir_path(dir).unwrap_or_default();
                rows::files_under(&status, group, path, self.path_filter()).collect()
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
                let steps = stage_steps(&files);
                let task = self
                    .model
                    .update(cx, |model, cx| model.run_git_ops(project, steps, what, cx));
                self.track(project, key, task, cx);
            }
            RowAction::Unstage => {
                let initial = status.branch.oid.is_none();
                let what = format!("No se pudo quitar {} del índice", describe(&files));
                let paths = ops::index_paths(files.iter().copied());
                let steps = ops::batches(&paths)
                    .into_iter()
                    .map(|paths| ops::unstage(paths, initial))
                    .collect();
                let task = self
                    .model
                    .update(cx, |model, cx| model.run_git_ops(project, steps, what, cx));
                self.track(project, key, task, cx);
            }
            RowAction::Discard => {
                self.confirm = Confirm::new(project, &files);
                if self.confirm.is_none() {
                    self.model.update(cx, |model, cx| {
                        model.notify_info(
                            "No hay nada que descartar aquí",
                            Some(
                                "Los submódulos y los repositorios anidados se gestionan \
                                 desde su carpeta."
                                    .to_owned(),
                            ),
                            None,
                            cx,
                        )
                    });
                }
                // Enter la acepta y Esc la cierra.
                window.focus(&self.focus, cx);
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
        project: ProjectId,
        path: &str,
        cx: &Context<'_, Self>,
    ) -> Option<String> {
        let info = self.model.read(cx).git(project)?.info.clone()?;
        info.project_rel(path.trim_end_matches('/'))
            .map(str::to_owned)
    }

    /// Marca `key` como ocupada en `project` mientras corre `task`.
    pub(super) fn track(
        &mut self,
        project: ProjectId,
        key: String,
        task: Option<Task<()>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(task) = task else {
            return;
        };
        let key = (project, key);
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

    /// `true` si hay una orden en curso para `key` en `project`.
    pub(super) fn is_busy(&self, project: ProjectId, key: &str) -> bool {
        self.busy
            .iter()
            .any(|(owner, busy)| *owner == project && busy == key)
    }

    /// Prepara todo lo que se ve en «Cambios». Sin filtro ni conflictos es
    /// `git add -A`; con ellos se preparan solo esos archivos, para no
    /// colar lo que está oculto ni dar un conflicto por resuelto.
    pub(crate) fn stage_all(&mut self, cx: &mut Context<'_, Self>) {
        let (Some(project), Some(status)) = (self.project, self.status.clone()) else {
            return;
        };
        let conflicts = rows::files_in(&status, Group::Conflicts, None)
            .next()
            .is_some();
        let steps = if self.filter.is_none() && !conflicts {
            vec![ops::stage_all()]
        } else {
            let files: Vec<&FileStatus> =
                rows::files_in(&status, Group::Changes, self.path_filter()).collect();
            stage_steps(&files)
        };
        if steps.is_empty() {
            return;
        }
        let task = self.model.update(cx, |model, cx| {
            model.run_git_ops(project, steps, "No se pudo preparar todo".to_owned(), cx)
        });
        self.track(project, STAGE_ALL.to_owned(), task, cx);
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

    /// Sincroniza la rama con el remoto en segundo plano.
    pub(crate) fn sync_remote(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let task = self
            .model
            .update(cx, |model, cx| model.git_sync(project, cx));
        self.track(project, "sync".to_owned(), task, cx);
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
        self.track(project, "branch".to_owned(), task, cx);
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
        assert!(RowAction::Discard.applies(Group::Changes));
    }
}
