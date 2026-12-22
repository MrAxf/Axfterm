//! Menú de una fila del grafo: clic derecho y Shift+F10 / tecla Menú.

use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, DismissEvent, Focusable as _, Pixels, Point, WeakEntity, Window, point,
};
use axf_ui::{icons, theme};

use axf_git::WebRemote;

use super::rows::Item;
use super::{GitGraphView, GraphAction, KeyboardMenu};

/// Una entrada: `(etiqueta, atajo, icono, acción)`.
type Entry = (
    &'static str,
    Option<&'static str>,
    &'static str,
    GraphAction,
);

/// Entradas de una fila; `None` es un separador. `web` es el texto del
/// enlace al remoto («Abrir en GitHub»), si lo hay; `expanded`, si el commit
/// ya enseña sus archivos.
fn entries(row: Item, web: Option<&'static str>, expanded: bool) -> Vec<Option<Entry>> {
    let item = |label, keys, icon, action| Some((label, keys, icon, action));
    match row {
        Item::Commit(_) => {
            let mut list = vec![
                item(
                    if expanded {
                        "Ocultar archivos"
                    } else {
                        "Ver archivos"
                    },
                    Some("Enter"),
                    icons::FOLDER_OPEN,
                    GraphAction::Toggle,
                ),
                item(
                    "Ver commit en una pestaña",
                    None,
                    icons::GIT_COMMIT,
                    GraphAction::ShowCommit,
                ),
            ];
            if let Some(label) = web {
                list.push(item(
                    label,
                    None,
                    icons::EXTERNAL_LINK,
                    GraphAction::OpenWeb,
                ));
            }
            list.extend([
                None,
                item("Copiar hash", None, icons::DUPLICATE, GraphAction::CopyHash),
                item(
                    "Copiar mensaje",
                    None,
                    icons::DUPLICATE,
                    GraphAction::CopyMessage,
                ),
            ]);
            list
        }
        Item::File { .. } => vec![
            item(
                "Ver diff",
                Some("Enter"),
                icons::FILE_DIFF,
                GraphAction::OpenDiff,
            ),
            item(
                "Abrir archivo",
                Some("Ctrl+O"),
                icons::FILE,
                GraphAction::OpenFile,
            ),
            None,
            item("Copiar ruta", None, icons::DUPLICATE, GraphAction::CopyPath),
            item(
                "Copiar hash del commit",
                None,
                icons::DUPLICATE,
                GraphAction::CopyHash,
            ),
        ],
        Item::Loading(_) | Item::LoadMore => Vec::new(),
    }
}

/// Rellena `menu` con las entradas de `row`.
pub(super) fn build(
    menu: PopupMenu,
    view: WeakEntity<GitGraphView>,
    row: Item,
    web: Option<&'static str>,
    expanded: bool,
) -> PopupMenu {
    let mut menu = menu;
    for entry in entries(row, web, expanded) {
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

impl GitGraphView {
    /// Abre el menú de la fila seleccionada junto a ella.
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        let web = self.web.as_ref().map(WebRemote::label);
        let expanded = self.is_expanded(row);
        if entries(row, web, expanded).is_empty() {
            return;
        }
        let position = self.row_position(index, cx);
        let weak = cx.entity().downgrade();
        let view = PopupMenu::build(window, cx, |menu, _, _| {
            build(menu, weak.clone(), row, web, expanded)
        });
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
    fn row_position(&self, index: usize, cx: &App) -> Point<Pixels> {
        let metrics = theme::metrics(cx);
        let state = self.scroll.0.borrow();
        let bounds = state.base_handle.bounds();
        let offset = state.base_handle.offset();
        let y = bounds.origin.y + offset.y + metrics.row_height() * (index as f32 + 1.0);
        let y = y.clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
        point(bounds.origin.x + metrics.list_indent() * 2.0, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_and_file_menus() {
        let labels = |row| {
            entries(row, Some("Abrir en GitHub"), false)
                .into_iter()
                .flatten()
                .map(|(label, ..)| label)
                .collect::<Vec<_>>()
        };
        assert!(labels(Item::Commit(0)).contains(&"Copiar hash"));
        assert!(labels(Item::Commit(0)).contains(&"Abrir en GitHub"));
        assert!(
            entries(Item::Commit(0), None, false)
                .into_iter()
                .flatten()
                .all(|(_, _, _, action)| action != GraphAction::OpenWeb)
        );
        let toggle = |expanded| entries(Item::Commit(0), None, expanded)[0].map(|entry| entry.0);
        assert_eq!(toggle(false), Some("Ver archivos"));
        assert_eq!(toggle(true), Some("Ocultar archivos"));
        assert!(labels(Item::File { commit: 0, file: 0 }).contains(&"Ver diff"));
        assert!(entries(Item::LoadMore, None, false).is_empty());
    }
}
