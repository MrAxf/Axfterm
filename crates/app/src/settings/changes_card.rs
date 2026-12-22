//! Lista de cambios sin guardar sobre el pie: «antes → ahora», ir a la fila
//! y deshacer uno a uno.

use axf_ui::components::SurfaceExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::theme;

use super::SettingsView;
use super::draft::changes::Change;

impl SettingsView {
    pub(super) fn render_changes_card(
        &self,
        changes: &[Change],
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rows: Vec<AnyElement> = changes
            .iter()
            .enumerate()
            .map(|(index, change)| self.change_row(index, change, cx))
            .collect();
        // Justo encima del pie.
        let bottom = metrics.spacing_lg() + metrics.control_height_md() + metrics.spacing_xs();
        div()
            .absolute()
            .left(metrics.spacing_lg())
            .bottom(bottom)
            .w(metrics.settings_changes_width())
            .overlay_surface(ui, metrics)
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.changes_open = false;
                cx.notify();
            }))
            .p(metrics.spacing_xs())
            .child(
                div()
                    .px(metrics.spacing_sm())
                    .py(metrics.spacing_xs())
                    .text_size(metrics.text_xs())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.subtle)
                    .child("Cambios sin guardar"),
            )
            .child(
                div()
                    .id("settings-changes")
                    .flex()
                    .flex_col()
                    .max_h(metrics.font_size * 22.0)
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any_element()
    }

    fn change_row(&self, index: usize, change: &Change, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (section, target) = (change.section, change.target.clone());
        let place = match change.group.filter(|group| *group != change.label) {
            Some(group) => format!("{} › {group}", section.label()),
            None => section.label().to_owned(),
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .pr(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .hover(|this| this.bg(ui.ghost_hover))
            .child(
                div()
                    .id(("settings-change", index))
                    .flex_1()
                    .min_w_0()
                    .px(metrics.spacing_sm())
                    .py(metrics.spacing_xs())
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go_to(section, target.clone(), window, cx);
                    }))
                    .child(change.label.clone())
                    .child(
                        div()
                            .flex()
                            .gap(metrics.spacing_xs())
                            .text_size(metrics.text_xs())
                            .text_color(ui.subtle)
                            .whitespace_nowrap()
                            .child(div().flex_shrink_0().child(format!("{place} ·")))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(change.from.clone()),
                            )
                            .child("→")
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ui.muted)
                                    .child(change.to.clone()),
                            ),
                    )
                    .when(change.target.is_none(), |this| this.cursor_default()),
            )
            .child(self.undo_button(
                format!("settings-change-undo-{index}"),
                "Deshacer",
                change.undo.clone(),
                cx,
            ))
            .into_any_element()
    }
}
