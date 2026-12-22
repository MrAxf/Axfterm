//! Confirmación de un descarte: qué se pierde, qué pasa con ella si el
//! repo cambia mientras está abierta y su tarjeta.

use axf_git::{FileStatus, Group, Status, StatusKind};
use axf_ui::gpui::{AnyElement, Context};
use axf_workspace::ProjectId;

use super::GitView;
use crate::right_dock::parts::{self, ConfirmText};

/// Acción destructiva pendiente de confirmar en la propia sección.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Confirm {
    pub(super) project: ProjectId,
    /// Archivos con seguimiento cuyos cambios se descartan.
    pub(super) tracked: Vec<String>,
    /// Archivos sin seguimiento que se borran.
    pub(super) untracked: Vec<String>,
}

impl Confirm {
    /// Descarte de `files`; `None` si no hay nada que se pueda descartar.
    pub(super) fn new(project: ProjectId, files: &[&FileStatus]) -> Option<Self> {
        let (untracked, tracked): (Vec<&FileStatus>, Vec<&FileStatus>) = files
            .iter()
            .filter(|file| file.can_discard())
            .partition(|file| file.kind == StatusKind::Untracked);
        let paths = |files: Vec<&FileStatus>| files.iter().map(|file| file.path.clone()).collect();
        let confirm = Self {
            project,
            tracked: paths(tracked),
            untracked: paths(untracked),
        };
        (confirm.count() > 0).then_some(confirm)
    }

    fn count(&self) -> usize {
        self.tracked.len() + self.untracked.len()
    }

    /// Quita lo que ya no está pendiente en `status`. Devuelve `false` si
    /// no queda nada que confirmar.
    pub(super) fn retain(&mut self, status: &Status) -> bool {
        let pending = |path: &String, untracked: bool| {
            status.files.iter().any(|file| {
                &file.path == path
                    && file.groups().contains(&Group::Changes)
                    && (file.kind == StatusKind::Untracked) == untracked
            })
        };
        self.tracked.retain(|path| pending(path, false));
        self.untracked.retain(|path| pending(path, true));
        self.count() > 0
    }

    /// «src/main.rs» o «3 archivos».
    pub(super) fn label(&self) -> String {
        match (self.tracked.as_slice(), self.untracked.as_slice()) {
            ([path], []) | ([], [path]) => path.clone(),
            _ => format!("{} archivos", self.count()),
        }
    }

    /// Pregunta, consecuencia y verbo del botón.
    fn texts(&self) -> (String, String, &'static str) {
        let label = self.label();
        match (self.tracked.is_empty(), self.untracked.len()) {
            (true, 1) => (
                format!("¿Borrar {label}?"),
                "No tiene seguimiento: no se puede recuperar.".to_owned(),
                "Borrar",
            ),
            (true, _) => (
                format!("¿Borrar {label}?"),
                "No tienen seguimiento: no se pueden recuperar.".to_owned(),
                "Borrar",
            ),
            (false, 0) => (
                format!("¿Descartar los cambios de {label}?"),
                "No se puede deshacer.".to_owned(),
                "Descartar",
            ),
            (false, new) => (
                format!("¿Descartar los cambios de {label}?"),
                format!(
                    "No se puede deshacer. {}",
                    if new == 1 {
                        "Uno no tiene seguimiento y se borra.".to_owned()
                    } else {
                        format!("{new} no tienen seguimiento y se borran.")
                    }
                ),
                "Descartar",
            ),
        }
    }
}

impl GitView {
    /// Acepta la confirmación abierta: descarta en segundo plano.
    pub(super) fn accept_confirm(&mut self, cx: &mut Context<'_, Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        let what = format!("No se pudo descartar {}", confirm.label());
        let project = confirm.project;
        let task = self.model.update(cx, |model, cx| {
            model.git_discard(project, confirm.tracked, confirm.untracked, what, cx)
        });
        self.track(project, "discard".to_owned(), task, cx);
        cx.notify();
    }

    /// Cancela la confirmación abierta.
    pub(super) fn cancel_confirm(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }

    /// Tarjeta roja con la pregunta y sus botones.
    pub(super) fn render_confirm(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let (question, detail, verb) = self.confirm.as_ref()?.texts();
        let text = ConfirmText {
            question,
            subject: None,
            detail,
            verb,
        };
        Some(parts::confirm_card(
            "git",
            text,
            cx.listener(|this, _, _, cx| this.cancel_confirm(cx)),
            cx.listener(|this, _, _, cx| this.accept_confirm(cx)),
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::status::parse;

    const STATUS: &str = concat!(
        "# branch.oid abc\0# branch.head main\0",
        "1 .M N... 100644 100644 100644 a b src/a.rs\0",
        "1 .M SC.. 160000 160000 160000 a b vendor/lib\0",
        "? nuevo.txt\0",
        "? anidado/\0",
    );

    fn confirm(status: &Status) -> Option<Confirm> {
        let files: Vec<&FileStatus> = status.files.iter().collect();
        Confirm::new(ProjectId::new(1), &files)
    }

    #[test]
    fn nested_repos_and_submodules_are_never_discarded() {
        let confirm = confirm(&parse(STATUS)).expect("hay algo que descartar");
        assert_eq!(confirm.tracked, ["src/a.rs"]);
        assert_eq!(confirm.untracked, ["nuevo.txt"]);
        assert_eq!(confirm.label(), "2 archivos");
        assert!(confirm.texts().1.contains("Uno no tiene seguimiento"));
    }

    #[test]
    fn it_follows_the_repo() {
        let mut confirm = confirm(&parse(STATUS)).expect("hay algo que descartar");
        // `nuevo.txt` se ha preparado: borrarlo ya no es lo que se confirmó.
        let status = parse(concat!(
            "# branch.oid abc\0# branch.head main\0",
            "1 .M N... 100644 100644 100644 a b src/a.rs\0",
            "1 A. N... 000000 100644 100644 0 b nuevo.txt\0",
        ));
        assert!(confirm.retain(&status));
        assert_eq!(confirm.label(), "src/a.rs");
        assert!(!confirm.retain(&parse("# branch.oid abc\0")));
    }
}
