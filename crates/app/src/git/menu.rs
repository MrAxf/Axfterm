//! Menú de una fila de Git: lo usan el clic derecho y Shift+F10 / tecla
//! Menú. Cada entrada es una [`RowAction`] sobre la fila.

use axf_git::Group;
use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, DismissEvent, Focusable as _, Pixels, Point, WeakEntity, Window, point,
};
use axf_ui::{icons, theme};

use super::rows::Row;
use super::{GitView, KeyboardMenu, RowAction};

/// Una entrada: `(etiqueta, atajo, icono, acción)`.
type Entry = (&'static str, Option<&'static str>, &'static str, RowAction);

/// Entradas de una fila; `None` es un separador.
fn entries(row: Row) -> Vec<Option<Entry>> {
    let item = |label, keys, icon, action| Some((label, keys, icon, action));
    let stage = |label| item(label, Some("Espacio"), icons::PLUS, RowAction::Stage);
    let unstage = |label| {
        item(
            label,
            Some("Espacio"),
            icons::WINDOW_MINIMIZE,
            RowAction::Unstage,
        )
    };
    let discard = |label| item(label, Some("Supr"), icons::UNDO, RowAction::Discard);
    let reveal = item(
        "Mostrar en el explorador",
        None,
        icons::FILE_TREE,
        RowAction::Reveal,
    );
    let copy = item("Copiar ruta", None, icons::DUPLICATE, RowAction::CopyPath);
    match row {
        Row::Group { group, .. } => {
            let mut list = Vec::new();
            if RowAction::Stage.applies(group) {
                list.push(stage("Preparar todos"));
            }
            if RowAction::Unstage.applies(group) {
                list.push(unstage("Quitar todos del índice"));
            }
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(discard("Descartar todos…"));
            }
            list
        }
        Row::Dir { group, .. } => {
            let mut list = Vec::new();
            if RowAction::Stage.applies(group) {
                list.push(stage("Preparar carpeta"));
            }
            if RowAction::Unstage.applies(group) {
                list.push(unstage("Quitar carpeta del índice"));
            }
            list.push(None);
            list.push(reveal);
            list.push(copy);
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(discard("Descartar carpeta…"));
            }
            list
        }
        Row::File { group, .. } => {
            let mut list = vec![item(
                "Ver diff",
                Some("Enter"),
                icons::FILE_DIFF,
                RowAction::OpenDiff,
            )];
            if group == Group::Conflicts {
                list.push(item(
                    "Marcar como resuelto",
                    Some("Espacio"),
                    icons::CHECK,
                    RowAction::Stage,
                ));
            } else if RowAction::Stage.applies(group) {
                list.push(stage("Preparar"));
            }
            if RowAction::Unstage.applies(group) {
                list.push(unstage("Quitar del índice"));
            }
            list.push(None);
            list.push(item(
                "Abrir archivo",
                Some("Ctrl+O"),
                icons::FILE,
                RowAction::OpenFile,
            ));
            list.push(reveal);
            list.push(copy);
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(discard("Descartar cambios…"));
            }
            list
        }
    }
}

/// Rellena `menu` con las entradas de `row`.
pub(super) fn build(menu: PopupMenu, view: WeakEntity<GitView>, row: Row) -> PopupMenu {
    let mut menu = menu;
    for entry in entries(row) {
        let Some((label, keys, icon, action)) = entry else {
            menu = menu.separator();
            continue;
        };
        let view = view.clone();
        menu = menu.entry(MenuEntry::new(label).icon(icon).keys_opt(keys).on_click(
            move |_, window, cx| {
                view.update(cx, |view, cx| view.run(row, action, window, cx))
                    .ok();
            },
        ));
    }
    menu
}

impl GitView {
    /// Abre el menú de la fila seleccionada junto a ella (Shift+F10 / Menú).
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        let depth = usize::from(super::cursor::row_depth(&row));
        let position = self.row_position(index, depth, cx);
        let weak = cx.entity().downgrade();
        let view = PopupMenu::build(window, cx, |menu, _, _| build(menu, weak.clone(), row));
        let subscription =
            cx.subscribe_in(&view, window, |this, _, _: &DismissEvent, window, cx| {
                this.menu = None;
                window.focus(&this.focus, cx);
                cx.notify();
            });
        window.focus(&view.focus_handle(cx), cx);
        self.menu = Some(KeyboardMenu {
            view,
            position,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Esquina inferior izquierda de una fila en coordenadas de ventana.
    fn row_position(&self, index: usize, depth: usize, cx: &App) -> Point<Pixels> {
        let metrics = theme::metrics(cx);
        let state = self.scroll.0.borrow();
        let bounds = state.base_handle.bounds();
        let offset = state.base_handle.offset();
        let indent = metrics.list_indent() * (depth as f32 + 1.0);
        let y = bounds.origin.y + offset.y + metrics.row_height() * (index as f32 + 1.0);
        let y = y.clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
        point(bounds.origin.x + indent, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(row: Row) -> Vec<&'static str> {
        entries(row)
            .into_iter()
            .flatten()
            .map(|(label, ..)| label)
            .collect()
    }

    #[test]
    fn staged_file_offers_unstage_not_discard() {
        let labels = labels(Row::File {
            group: Group::Staged,
            index: 0,
            depth: 1,
        });
        assert!(
            labels
                .iter()
                .any(|label| label.starts_with("Quitar del índice"))
        );
        assert!(!labels.iter().any(|label| label.starts_with("Descartar")));
    }

    #[test]
    fn conflicts_are_marked_resolved() {
        let labels = labels(Row::File {
            group: Group::Conflicts,
            index: 0,
            depth: 1,
        });
        assert!(
            labels
                .iter()
                .any(|label| label.starts_with("Marcar como resuelto"))
        );
    }

    #[test]
    fn changes_group_can_be_discarded() {
        let labels = labels(Row::Group {
            group: Group::Changes,
            count: 2,
            expanded: true,
        });
        assert!(
            labels
                .iter()
                .any(|label| label.starts_with("Descartar todos"))
        );
    }
}
