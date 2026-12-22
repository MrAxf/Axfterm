//! Menú de una fila del explorador: las acciones de su regla de apertura y
//! las operaciones de ruta. Lo usan el clic derecho y Shift+F10 / tecla Menú.

use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, DismissEvent, Entity, Focusable as _, Pixels, Point, Window, point,
};
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use super::tree::{Row, RowKind};
use super::{ExplorerView, KeyboardMenu};
use crate::model::AppModel;

/// Rellena `menu` con las entradas de `row`.
pub(super) fn build(
    menu: PopupMenu,
    model: &Entity<AppModel>,
    project: ProjectId,
    row: &Row,
    cx: &App,
) -> PopupMenu {
    let rel = row.rel.clone();
    let mut menu = menu;
    match row.kind {
        RowKind::File => {
            let rule = model.read(cx).file_rules().find(&rel).cloned();
            match rule {
                Some(rule) => {
                    let default = rule.default_action().cloned();
                    menu = menu.section(rule.name.clone());
                    for action in rule.actions {
                        let is_default = default.as_ref() == Some(&action);
                        let model = model.clone();
                        let rel = rel.clone();
                        menu = menu.entry(
                            MenuEntry::new(action.label.clone())
                                .icon(icons::PLAYER_PLAY)
                                .keys_opt(is_default.then_some("Enter"))
                                .on_click(move |_, window, cx| {
                                    model.update(cx, |model, cx| {
                                        model.run_file_action(project, &rel, &action, window, cx);
                                    });
                                }),
                        );
                    }
                    menu = menu.separator();
                }
                None => {
                    let model = model.clone();
                    let rel = rel.clone();
                    menu = menu
                        .entry(
                            MenuEntry::new("Abrir")
                                .icon(icons::EXTERNAL_LINK)
                                .keys("Enter")
                                .on_click(move |_, _, cx| {
                                    model.update(cx, |model, cx| {
                                        model.open_with_system(project, &rel, cx);
                                    });
                                }),
                        )
                        .separator();
                }
            }
        }
        RowKind::Dir { .. } => {
            let model = model.clone();
            let rel = rel.clone();
            menu = menu
                .entry(
                    MenuEntry::new("Nueva terminal aquí")
                        .icon(icons::TERMINAL)
                        .on_click(move |_, window, cx| {
                            model.update(cx, |model, cx| {
                                model.new_terminal_in_dir(project, &rel, window, cx);
                            });
                        }),
                )
                .separator();
        }
        RowKind::Loading | RowKind::Error(_) => return menu,
    }
    let insert = model.clone();
    let insert_rel = rel.clone();
    menu = menu.section("Ruta").entry(
        MenuEntry::new("Insertar ruta en la terminal")
            .icon(icons::TERMINAL_PROMPT)
            .keys("Ctrl+Enter")
            .on_click(move |_, _, cx| {
                insert.update(cx, |model, cx| {
                    model.insert_paths(project, std::slice::from_ref(&insert_rel), cx);
                });
            }),
    );
    if row.kind == RowKind::File {
        let system = model.clone();
        let system_rel = rel.clone();
        menu = menu.entry(
            MenuEntry::new("Abrir con la aplicación del sistema")
                .icon(icons::EXTERNAL_LINK)
                .on_click(move |_, _, cx| {
                    system.update(cx, |model, cx| {
                        model.open_with_system(project, &system_rel, cx)
                    });
                }),
        );
    }
    let reveal = model.clone();
    let reveal_rel = rel.clone();
    let copy = model.clone();
    let copy_rel = rel.clone();
    let copy_relative = model.clone();
    let relative_rel = rel;
    menu.entry(
        MenuEntry::new("Mostrar en el explorador del sistema")
            .icon(icons::FOLDER_OPEN)
            .on_click(move |_, _, cx| {
                reveal.update(cx, |model, cx| {
                    model.reveal_in_system(project, &reveal_rel, cx)
                });
            }),
    )
    .separator()
    .entry(
        MenuEntry::new("Copiar ruta")
            .icon(icons::DUPLICATE)
            .keys("Ctrl+C")
            .on_click(move |_, _, cx| {
                copy.update(cx, |model, cx| {
                    model.copy_path(project, &copy_rel, false, cx)
                });
            }),
    )
    .entry(
        MenuEntry::new("Copiar ruta relativa")
            .icon(icons::DUPLICATE)
            .keys("Ctrl+Shift+C")
            .on_click(move |_, _, cx| {
                copy_relative.update(cx, |model, cx| {
                    model.copy_path(project, &relative_rel, true, cx)
                });
            }),
    )
}

impl ExplorerView {
    /// Abre el menú de la fila seleccionada junto a ella (Shift+F10 / Menú).
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(project), Some(row)) = (self.project, self.cursor_row(cx)) else {
            return;
        };
        let model = self.model.clone();
        let position = self.row_position(&row, cx);
        let view = PopupMenu::build(window, cx, |menu, _, cx| {
            build(menu, &model, project, &row, cx)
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
    fn row_position(&self, row: &Row, cx: &App) -> Point<Pixels> {
        let metrics = theme::metrics(cx);
        let state = self.scroll.0.borrow();
        let bounds = state.base_handle.bounds();
        let offset = state.base_handle.offset();
        let index = self
            .rows
            .iter()
            .position(|candidate| candidate.rel == row.rel && candidate.is_entry())
            .unwrap_or(0);
        let indent = metrics.list_indent() * (row.depth as f32 + 1.0);
        let y = bounds.origin.y + offset.y + metrics.row_height() * (index as f32 + 1.0);
        let y = y.clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
        point(bounds.origin.x + indent, y)
    }
}
