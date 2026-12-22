//! Tarjeta del Compose del proyecto: fichero, cuántos servicios hay en
//! marcha (con un segmento por contenedor) y un solo botón, «Levantar» si
//! falta alguno o «Bajar…» si están todos.

use axf_containers::Container;
use axf_ui::components::{Button, Icon, IconSize, text_tooltip};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use super::ContainersView;
use super::row::{SLIM_UNITS, state_color};
use crate::actions::{ComposeDown, ComposeUp};
use crate::right_dock::parts::clipped;

impl ContainersView {
    /// Contenedores de Compose del proyecto actual, filtrados o no.
    pub(super) fn compose_containers(&self) -> Vec<&Container> {
        self.containers
            .iter()
            .zip(&self.owners)
            .filter(|(container, owner)| {
                container.compose.is_some()
                    && owner.is_some_and(|(owner, _)| Some(owner) == self.project)
            })
            .map(|(container, _)| container)
            .collect()
    }

    /// `true` si el proyecto tiene stack propio o fichero Compose.
    pub(super) fn has_compose(&self) -> bool {
        self.compose_file.is_some() || !self.compose_containers().is_empty()
    }

    pub(super) fn render_compose(
        &self,
        units: f32,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        if self.show_all || !self.has_compose() {
            return None;
        }
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let slim = units < SLIM_UNITS;
        let containers = self.compose_containers();
        let total = containers.len();
        let active = containers
            .iter()
            .filter(|container| container.state.is_active())
            .count();
        let busy = containers.iter().any(|container| {
            self.busy.contains(&container.id)
                || container.compose.as_ref().is_some_and(|compose| {
                    self.busy.contains(&format!("stack:{}", compose.project))
                })
        });
        let summary = match total {
            0 => "Sin levantar".to_owned(),
            _ if slim => format!("{active}/{total} en marcha"),
            _ => format!("{active} de {total} en marcha"),
        };
        let meter = (total > 0).then(|| {
            div()
                .flex()
                .gap(metrics.hairline() * 2.0)
                .max_w(metrics.stack_meter_width())
                .pt(metrics.spacing_xxs())
                .children(containers.iter().enumerate().map(|(index, container)| {
                    div()
                        .id(("compose-segment", index))
                        .flex_1()
                        .h(metrics.spacing_xxs())
                        .rounded(metrics.radius_full())
                        .bg(state_color(container, ui))
                        .tooltip(text_tooltip(format!(
                            "{}: {}",
                            container.display_name(),
                            container.status_text()
                        )))
                }))
        });
        let button = if busy {
            Button::new("compose-busy", "Aplicando")
                .spinning(true)
                .disabled(true)
        } else if total > 0 && active == total {
            Button::new("compose-down", "Bajar…")
                .when(!slim, |button| button.icon(icons::ARROW_BAR_DOWN))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ComposeDown), cx))
        } else {
            Button::new("compose-up", "Levantar")
                .primary()
                .when(!slim, |button| button.icon(icons::ARROW_BAR_UP))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ComposeUp), cx))
        };
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_sm())
                .mx(metrics.spacing_sm())
                .mb(metrics.spacing_sm())
                .p(metrics.spacing_sm())
                .rounded(metrics.radius_lg())
                .bg(ui.surface_raised)
                .border_1()
                .border_color(ui.divider)
                .when(!slim, |this| {
                    this.child(Icon::new(icons::STACK).size(IconSize::Md).color(ui.accent))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            clipped()
                                .font_family(mono)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.text)
                                .child(self.compose_file.unwrap_or("Compose")),
                        )
                        .child(
                            clipped()
                                .text_size(metrics.palette_meta_size())
                                .text_color(ui.subtle)
                                .child(summary),
                        )
                        .children(meter),
                )
                .child(div().flex_shrink_0().child(button.small()))
                .into_any_element(),
        )
    }
}
