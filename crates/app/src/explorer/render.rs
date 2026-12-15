//! Pintado del explorador: cabecera, filas virtualizadas, estados vacíos y
//! menú de teclado.

use axf_ui::components::{ControlSize, EmptyState, IconButton, IconSize, ListRow, SectionHeader};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, ExternalDragPayload, ExternalPaths,
    FileDragPaths, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, uniform_list,
};
use axf_ui::{icons, theme};

use super::tree::{DirState, RowKind};
use super::{ExplorerEvent, ExplorerView, file_icons, menu};
use crate::actions::{EXPLORER_CONTEXT, RefreshExplorer, explorer as nav};
use crate::panes::drag::DragGhost;

impl ExplorerView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let project_name = self
            .project
            .and_then(|id| self.model.read(cx).workspace.project(id))
            .map(|project| project.name.clone());
        let this = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .mt(metrics.spacing_xs())
            .mb(metrics.spacing_xs())
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(metrics.spacing_xs())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pl(metrics.spacing_xs())
                    .child(SectionHeader::new("Archivos"))
                    .when_some(project_name, |this, name| {
                        this.child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.muted)
                                .child(name),
                        )
                    }),
            )
            .child(
                IconButton::new("explorer-refresh", icons::RESTART)
                    .size(ControlSize::Sm)
                    .icon_size(IconSize::Md)
                    .tooltip("Refrescar")
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(RefreshExplorer), cx);
                    }),
            )
            .child(
                IconButton::new("explorer-collapse", icons::COLLAPSE_ALL)
                    .size(ControlSize::Sm)
                    .icon_size(IconSize::Md)
                    .tooltip("Plegar todo")
                    .on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.collapse_all(cx)).ok();
                    }),
            )
            .into_any_element()
    }

    fn render_body(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.project.is_none() {
            return EmptyState::new(
                icons::FOLDER,
                "Sin proyecto",
                "Abre una terminal en un proyecto para ver sus archivos.",
            )
            .compact()
            .into_any_element();
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return crate::right_dock::ssh_unavailable(icons::FOLDER);
        }
        match self.tree.dir("") {
            None | Some(DirState::Loading) => {
                return EmptyState::new(icons::LOADER, "Leyendo archivos…", "")
                    .compact()
                    .into_any_element();
            }
            Some(DirState::Failed(error)) => {
                return EmptyState::new(
                    icons::ALERT_CIRCLE,
                    "No se pudo leer el proyecto",
                    error.clone(),
                )
                .compact()
                .into_any_element();
            }
            Some(DirState::Ready(entries)) if entries.is_empty() => {
                return EmptyState::new(icons::FOLDER, "Carpeta vacía", "")
                    .compact()
                    .into_any_element();
            }
            Some(DirState::Ready(_)) => {}
        }
        let metrics = theme::metrics(cx);
        uniform_list(
            "explorer-rows",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                let focused = this.focus.is_focused(window);
                range
                    .map(|index| this.render_row(index, focused, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .px(metrics.spacing_xs())
        .pb(metrics.spacing_sm())
        .into_any_element()
    }

    fn render_row(&self, index: usize, focused: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let id = SharedString::from(format!("explorer-row-{index}"));
        match &row.kind {
            RowKind::Loading => {
                return ListRow::new(id, "Cargando…")
                    .indent(row.depth)
                    .disclosure_lane(true)
                    .icon(icons::LOADER)
                    .dimmed(true)
                    .into_any_element();
            }
            RowKind::Error(error) => {
                return ListRow::new(id, error.clone())
                    .indent(row.depth)
                    .disclosure_lane(true)
                    .icon(icons::ALERT_CIRCLE)
                    .dimmed(true)
                    .into_any_element();
            }
            RowKind::Dir { .. } | RowKind::File => {}
        }
        let selected = self.cursor.as_deref() == Some(row.rel.as_str());
        let (disclosure, icon) = match row.kind {
            RowKind::Dir { expanded } => (Some(expanded), file_icons::for_dir(expanded)),
            _ => (None, file_icons::for_file(&row.name)),
        };
        let badge = self
            .project
            .and_then(|project| self.model.read(cx).git_badge(project, &row.rel));
        let ui = theme::tokens(cx);
        let this = cx.entity().downgrade();
        let toggle = this.clone();
        let click_row = row.clone();
        let toggle_rel = row.rel.clone();
        let list_row = ListRow::new(id, row.name.clone())
            .indent(row.depth)
            .disclosure(disclosure)
            .disclosure_lane(true)
            .icon(icon)
            .dimmed(row.symlink)
            .label_color(badge.map(|badge| crate::git::badge_color(badge, &ui)))
            .when_some(badge, |list_row, badge| {
                list_row.trailing(
                    div()
                        .text_size(theme::metrics(cx).palette_detail_size())
                        .text_color(crate::git::badge_color(badge, &ui))
                        .child(if row.is_dir() { "•" } else { badge.letter() }),
                )
            })
            .selected(selected)
            .focused(selected && focused)
            .on_click(move |event: &ClickEvent, window, cx| {
                this.update(cx, |this, cx| {
                    this.select(&click_row.rel, cx);
                    if click_row.is_dir() {
                        if event.click_count() == 1 {
                            this.toggle(&click_row.rel, cx);
                        }
                    } else if event.click_count() == 2 {
                        this.activate(&click_row, window, cx);
                    }
                })
                .ok();
            })
            .when(row.is_dir(), |list_row| {
                list_row.on_toggle(move |_, _, cx| {
                    toggle
                        .update(cx, |this, cx| this.toggle(&toggle_rel, cx))
                        .ok();
                })
            });

        let Some(project) = self.project else {
            return list_row.into_any_element();
        };
        let Some(location) = self.location.as_ref() else {
            return list_row.into_any_element();
        };
        let native = location.native_path(&row.rel);
        let is_dir = row.is_dir();
        let drag = ExternalPaths(vec![native.clone()].into());
        let ghost_title = SharedString::from(row.name.clone());
        let model = self.model.clone();
        let menu_row = row;
        div()
            .id(("explorer-drag", index))
            .on_drag(drag, move |_, _, _, cx| {
                let title = ghost_title.clone();
                cx.new(|_| DragGhost::new(title, icon))
            })
            .external_drag_payload(move |_: &ExternalPaths, _, _| {
                Some(ExternalDragPayload::Files(FileDragPaths::new([(
                    native.clone(),
                    is_dir,
                )])))
            })
            .child(list_row)
            .context_menu(move |popup, _, cx| menu::build(popup, &model, project, &menu_row, cx))
            .into_any_element()
    }
}

impl Render for ExplorerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.rows = self.tree.rows();
        if let Some(index) = self.take_reveal_index() {
            self.scroll_to(index);
        }
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        div()
            .id("explorer")
            .key_context(EXPLORER_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::First, _, cx| this.move_cursor(isize::MIN, cx)))
            .on_action(cx.listener(|this, _: &nav::Last, _, cx| this.move_cursor(isize::MAX, cx)))
            .on_action(
                cx.listener(|this, _: &nav::Activate, window, cx| this.activate_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::Collapse, _, cx| this.collapse_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::Expand, _, cx| this.expand_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::OpenMenu, window, cx| {
                this.open_keyboard_menu(window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::InsertPath, _, cx| this.insert_cursor_path(cx)))
            .on_action(
                cx.listener(|this, _: &nav::CopyPath, _, cx| this.copy_cursor_path(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &nav::CopyRelativePath, _, cx| {
                    this.copy_cursor_path(true, cx)
                }),
            )
            .on_action(cx.listener(|_, _: &nav::Escape, _, cx| cx.emit(ExplorerEvent::Dismiss)))
            .child(self.render_header(cx))
            .child(self.render_body(cx))
            .children(keyboard_menu)
    }
}
