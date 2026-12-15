//! Menú de una fila de Git: lo usan el clic derecho y Shift+F10 / tecla
//! Menú. Cada entrada es una [`RowAction`] sobre la fila.

use axf_git::Group;
use axf_ui::gpui::component::menu::{PopupMenu, PopupMenuItem};
use axf_ui::gpui::{
    App, Context, DismissEvent, Focusable as _, Pixels, Point, WeakEntity, Window, point,
};
use axf_ui::theme;

use super::rows::Row;
use super::{GitView, KeyboardMenu, RowAction};

/// `(etiqueta, acción)` de una fila; `None` es un separador.
fn entries(row: Row) -> Vec<Option<(&'static str, RowAction)>> {
    let item = |label, action| Some((label, action));
    match row {
        Row::Group { group, .. } => {
            let mut list = Vec::new();
            if RowAction::Stage.applies(group) {
                list.push(item("Preparar todos  (Espacio)", RowAction::Stage));
            }
            if RowAction::Unstage.applies(group) {
                list.push(item(
                    "Quitar todos del índice  (Espacio)",
                    RowAction::Unstage,
                ));
            }
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(item("Descartar todos…  (Supr)", RowAction::Discard));
            }
            list
        }
        Row::Dir { group, .. } => {
            let mut list = Vec::new();
            if RowAction::Stage.applies(group) {
                list.push(item("Preparar carpeta  (Espacio)", RowAction::Stage));
            }
            if RowAction::Unstage.applies(group) {
                list.push(item(
                    "Quitar carpeta del índice  (Espacio)",
                    RowAction::Unstage,
                ));
            }
            list.push(None);
            list.push(item("Mostrar en el explorador", RowAction::Reveal));
            list.push(item("Copiar ruta", RowAction::CopyPath));
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(item("Descartar carpeta…  (Supr)", RowAction::Discard));
            }
            list
        }
        Row::File { group, .. } => {
            let mut list = vec![item("Ver diff  (Enter)", RowAction::OpenDiff)];
            if group == Group::Conflicts {
                list.push(item("Marcar como resuelto  (Espacio)", RowAction::Stage));
            } else if RowAction::Stage.applies(group) {
                list.push(item("Preparar  (Espacio)", RowAction::Stage));
            }
            if RowAction::Unstage.applies(group) {
                list.push(item("Quitar del índice  (Espacio)", RowAction::Unstage));
            }
            list.push(None);
            list.push(item("Abrir archivo  (Ctrl+O)", RowAction::OpenFile));
            list.push(item("Mostrar en el explorador", RowAction::Reveal));
            list.push(item("Copiar ruta", RowAction::CopyPath));
            if RowAction::Discard.applies(group) {
                list.push(None);
                list.push(item("Descartar cambios…  (Supr)", RowAction::Discard));
            }
            list
        }
    }
}

/// Rellena `menu` con las entradas de `row`.
pub(super) fn build(menu: PopupMenu, view: WeakEntity<GitView>, row: Row) -> PopupMenu {
    let mut menu = menu;
    for entry in entries(row) {
        let Some((label, action)) = entry else {
            menu = menu.separator();
            continue;
        };
        let view = view.clone();
        menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.run(row, action, window, cx))
                .ok();
        }));
    }
    menu
}

impl GitView {
    /// Abre el menú de la fila seleccionada junto a ella (Shift+F10 / Menú).
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        let depth = usize::from(super::row_depth(&row));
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
            .map(|(label, _)| label)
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
    fn untracked_group_can_be_discarded() {
        let labels = labels(Row::Group {
            group: Group::Untracked,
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
