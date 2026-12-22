//! Una fila del árbol: guías de sangría (la de la carpeta del cursor en
//! acento), chevron, icono, nombre (con la coincidencia del filtro
//! resaltada y el color de git), acciones al pasar el ratón y, a la derecha,
//! la letra git en píldora o, en carpetas, un punto con el recuento.

use std::sync::Arc;

use axf_files::parent_rel;
use axf_git::{Badge, ChangeSummary, Decorations};
use axf_ui::components::{Icon, IconSize, ProfileIcon, ProfileIconSource, text_tooltip};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, ExternalDragPayload, ExternalPaths,
    FileDragPaths, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{brand, icons, theme};

use super::tree::{Row, RowKind};
use super::{ExplorerView, file_icons, menu};
use crate::panes::drag::DragGhost;
use crate::right_dock::parts;

/// Lo que comparten las filas de un pintado.
pub(super) struct RowContext {
    /// Decoraciones git (si el explorador las pinta).
    pub(super) decorations: Option<Arc<Decorations>>,
    /// Carpeta cuyas guías van en acento (la del cursor) y su profundidad.
    pub(super) hot: Option<(String, usize)>,
    /// Consulta del filtro, ya normalizada.
    pub(super) query: String,
    /// El árbol tiene el foco.
    pub(super) focused: bool,
    /// Filtro o «Cambios» activos.
    pub(super) narrowing: bool,
}

/// Nombre en plural y minúsculas de una decoración, para el recuento.
fn badge_words(badge: Badge, count: usize) -> &'static str {
    let one = count == 1;
    match badge {
        Badge::Untracked => "sin seguimiento",
        Badge::Added if one => "añadido",
        Badge::Added => "añadidos",
        Badge::Renamed if one => "renombrado",
        Badge::Renamed => "renombrados",
        Badge::Modified if one => "modificado",
        Badge::Modified => "modificados",
        Badge::Deleted if one => "borrado",
        Badge::Deleted => "borrados",
        Badge::Conflict => "en conflicto",
    }
}

/// «Contiene 3 cambios · 2 modificados · 1 en conflicto».
pub(super) fn summary_text(summary: &ChangeSummary) -> String {
    let total = summary.total();
    let mut text = format!(
        "Contiene {total} {}",
        if total == 1 { "cambio" } else { "cambios" }
    );
    for (badge, count) in &summary.by_badge {
        text.push_str(&format!(" · {count} {}", badge_words(*badge, *count)));
    }
    text
}

impl RowContext {
    /// Carpeta del cursor: la propia si es una carpeta desplegada, si no su
    /// carpeta padre.
    pub(super) fn hot_dir(cursor: Option<&Row>) -> Option<(String, usize)> {
        let row = cursor?;
        let dir = match row.kind {
            RowKind::Dir { expanded: true } => row.rel.as_str(),
            _ => parent_rel(&row.rel),
        };
        (!dir.is_empty()).then(|| (dir.to_owned(), axf_files::depth_of(dir)))
    }
}

impl ExplorerView {
    /// Pinta la fila `index` de las filas visibles.
    pub(super) fn render_row(
        &self,
        index: usize,
        context: &RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let id = SharedString::from(format!("explorer-row-{index}"));
        let indent = metrics.list_indent();
        let in_hot = context
            .hot
            .as_ref()
            .filter(|(dir, _)| {
                row.rel.starts_with(dir.as_str()) && row.rel[dir.len()..].starts_with('/')
            })
            .map(|(_, depth)| *depth);
        let guides = (0..row.depth).map(|level| {
            div()
                .flex_shrink_0()
                .h_full()
                .w(indent)
                .flex()
                .justify_center()
                .child(
                    div()
                        .h_full()
                        .w(metrics.hairline())
                        .bg(if in_hot == Some(level) {
                            ui.accent_muted
                        } else {
                            ui.divider
                        }),
                )
        });
        let base = div()
            .id(id.clone())
            .group(id.clone())
            .relative()
            .flex()
            .items_center()
            .h(metrics.row_height())
            .pr(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(Hsla::transparent_black())
            .text_size(metrics.text_md())
            .children(guides);
        let name = match &row.kind {
            RowKind::Loading | RowKind::Error(_) => {
                let (icon, text): (_, SharedString) = match &row.kind {
                    RowKind::Error(error) => (icons::ALERT_CIRCLE, error.clone().into()),
                    _ => (icons::LOADER, "Cargando…".into()),
                };
                return base
                    .child(div().flex_shrink_0().w(indent))
                    .child(
                        div()
                            .flex_shrink_0()
                            .mr(metrics.spacing_sm())
                            .child(Icon::new(icon).size(IconSize::Md).color(ui.subtle)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(ui.subtle)
                            .child(text),
                    )
                    .into_any_element();
            }
            RowKind::Dir { .. } | RowKind::File => row.name.clone(),
        };
        let selected = self.cursor.as_deref() == Some(row.rel.as_str());
        let is_dir = row.is_dir();
        let expanded = matches!(row.kind, RowKind::Dir { expanded: true });
        let badge = context
            .decorations
            .as_ref()
            .and_then(|decorations| decorations.get(&row.rel));
        let badge_color = badge.map(|badge| crate::git::badge_color(badge, &ui));

        // Chevron: en el árbol normal pliega y despliega; con filtro solo
        // indica (todo está desplegado).
        let chevron = {
            let lane = div()
                .id(SharedString::from(format!("explorer-chev-{index}")))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(indent)
                .h_full();
            if is_dir {
                let toggle = cx.entity().downgrade();
                let rel = row.rel.clone();
                let narrowing = context.narrowing;
                lane.child(
                    Icon::new(if expanded {
                        icons::CHEVRON_DOWN
                    } else {
                        icons::CHEVRON_RIGHT
                    })
                    .size(IconSize::Xs)
                    .color(ui.subtle),
                )
                .when(!narrowing, |lane| {
                    lane.on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        toggle
                            .update(cx, |this, cx| {
                                this.select(&rel, cx);
                                this.toggle(&rel, cx);
                            })
                            .ok();
                    })
                })
            } else {
                lane
            }
        };
        let icon_path = if is_dir {
            file_icons::for_dir(expanded)
        } else {
            file_icons::for_file(&row.name)
        };
        let icon = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(metrics.icon_lg())
            .mr(metrics.spacing_xs())
            .when(row.symlink, |this| this.opacity(0.55))
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(icon_path))
                    .size(IconSize::Md)
                    .color(if is_dir {
                        ui.accent
                    } else {
                        brand::icon_color(icon_path, ui.muted)
                    }),
            );
        let text_color = if is_dir {
            ui.text
        } else {
            badge_color.unwrap_or(ui.text)
        };
        let label = parts::highlighted(name.clone(), &context.query, cx);
        let label = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(text_color)
            .when(badge.is_some() && !is_dir, |this| {
                this.font_weight(FontWeight::MEDIUM)
            })
            .when(row.symlink, |this| this.opacity(0.55))
            .child(label);

        // Acciones al pasar el ratón (y en la fila seleccionada).
        let actions = self.render_row_actions(index, &row, cx);
        let actions = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.hairline())
            .ml(metrics.spacing_xxs())
            .when(!selected, |this| {
                this.opacity(0.0)
                    .group_hover(id.clone(), |this| this.opacity(1.0))
            })
            .child(actions);

        let trailing = badge.zip(badge_color).map(|(badge, color)| {
            if is_dir {
                let tooltip = context
                    .decorations
                    .as_ref()
                    .map(|decorations| summary_text(&decorations.summary(&row.rel)))
                    .unwrap_or_default();
                div()
                    .id(SharedString::from(format!("explorer-dot-{index}")))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .w(metrics.icon_md())
                    .h_full()
                    .ml(metrics.spacing_xs())
                    .tooltip(text_tooltip(tooltip))
                    .child(
                        div()
                            .size(metrics.status_dot())
                            .rounded(metrics.radius_full())
                            .bg(color),
                    )
                    .into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!("explorer-badge-{index}")))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .min_w(metrics.icon_md())
                    .h(metrics.icon_md())
                    .px(metrics.spacing_xxs())
                    .ml(metrics.spacing_xs())
                    .rounded(metrics.radius_sm())
                    .bg(color.opacity(0.14))
                    .text_color(color)
                    .text_size(metrics.palette_meta_size())
                    .font_weight(FontWeight::BOLD)
                    .font_family(theme::state(cx).fonts.mono.clone())
                    .tooltip(text_tooltip(badge.label()))
                    .child(badge.letter())
                    .into_any_element()
            }
        });

        let this = cx.entity().downgrade();
        let click_row = row.clone();
        let narrowing = context.narrowing;
        let focused = context.focused;
        let list_row = base
            .when(selected && focused, |this| {
                this.bg(ui.ghost_hover)
                    .border_color(ui.accent_muted)
                    .shadow(vec![metrics.focus_glow(ui.glow)])
            })
            .when(selected && !focused, |this| this.bg(ui.ghost_active))
            .when(!selected, |this| {
                this.hover(move |this| this.bg(ui.ghost_hover))
            })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |event: &ClickEvent, window, cx| {
                this.update(cx, |this, cx| {
                    this.select(&click_row.rel, cx);
                    window.focus(&this.focus, cx);
                    if click_row.is_dir() {
                        if narrowing {
                            if event.click_count() == 2 {
                                this.reveal_from_filter(&click_row.rel, true, window, cx);
                            }
                        } else if event.click_count() == 1 {
                            this.toggle(&click_row.rel, cx);
                        }
                    } else if event.click_count() == 2 {
                        this.activate(&click_row, window, cx);
                    }
                })
                .ok();
            })
            .child(chevron)
            .child(icon)
            .child(label)
            .child(actions)
            .children(trailing);

        let (Some(project), Some(location)) = (self.project, self.location.as_ref()) else {
            return list_row.into_any_element();
        };
        let native = location.native_path(&row.rel);
        let drag = ExternalPaths(vec![native.clone()].into());
        let ghost_title = SharedString::from(row.name.clone());
        let model = self.model.clone();
        let menu_row = row;
        div()
            .id(("explorer-drag", index))
            .on_drag(drag, move |_, _, _, cx| {
                let title = ghost_title.clone();
                cx.new(|_| DragGhost::new(title, icon_path))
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

    /// Botones de la fila: nueva terminal (carpetas) o insertar la ruta
    /// (archivos), y el menú.
    fn render_row_actions(
        &self,
        index: usize,
        row: &Row,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let button = |id: String, icon: &'static str, tooltip: &'static str| {
            div()
                .id(SharedString::from(id))
                .flex()
                .items_center()
                .justify_center()
                .size(metrics.control_height_xs())
                .rounded(metrics.radius_sm())
                .cursor_pointer()
                .hover(move |this| this.bg(ui.ghost_active))
                .tooltip(text_tooltip(tooltip))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Icon::new(icon).size(IconSize::Sm).color(ui.muted))
        };
        let rel = row.rel.clone();
        let primary = if row.is_dir() {
            let model = self.model.clone();
            let project = self.project;
            button(
                format!("explorer-newterm-{index}"),
                icons::TERMINAL,
                "Nueva terminal aquí",
            )
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(project) = project {
                    model.update(cx, |model, cx| {
                        model.new_terminal_in_dir(project, &rel, window, cx);
                    });
                }
            })
        } else {
            let model = self.model.clone();
            let project = self.project;
            button(
                format!("explorer-insert-{index}"),
                icons::TERMINAL_PROMPT,
                "Insertar la ruta en la terminal (Ctrl+Enter)",
            )
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                if let Some(project) = project {
                    model.update(cx, |model, cx| {
                        model.insert_paths(project, std::slice::from_ref(&rel), cx);
                    });
                }
            })
        };
        let this = cx.entity().downgrade();
        let menu_rel = row.rel.clone();
        let more = button(
            format!("explorer-more-{index}"),
            icons::DOTS,
            "Más acciones (Shift+F10)",
        )
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            this.update(cx, |this, cx| {
                this.select(&menu_rel, cx);
                this.open_keyboard_menu(window, cx);
            })
            .ok();
        });
        div()
            .flex()
            .items_center()
            .gap(metrics.hairline())
            .child(primary)
            .child(more)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_reads_naturally() {
        let summary = ChangeSummary {
            by_badge: vec![(Badge::Conflict, 1), (Badge::Modified, 2)],
        };
        assert_eq!(
            summary_text(&summary),
            "Contiene 3 cambios · 1 en conflicto · 2 modificados"
        );
        let one = ChangeSummary {
            by_badge: vec![(Badge::Added, 1)],
        };
        assert_eq!(summary_text(&one), "Contiene 1 cambio · 1 añadido");
    }
}
