//! Raíl de iconos del panel derecho, siempre visible en el borde de la
//! ventana: el toggle del panel arriba, una entrada por sección de
//! [`super::PANELS`] debajo y los ajustes al pie.

use axf_ui::components::{IconButton, IconSize, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};
use axf_ui::{icons, theme};

use super::{PANELS, RightDockView};
use crate::actions::{OpenSettings, ToggleDock};
use crate::titlebar;

impl RightDockView {
    /// Pinta el raíl. `active` es la sección abierta (si el panel lo está).
    pub(super) fn render_rail(
        &self,
        active: Option<super::DockPanel>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let open = active.is_some();
        let button = |id: String, icon: &'static str, label: &str, command: &str| {
            IconButton::new(id, icon)
                .size_px(metrics.rail_button())
                .icon_size(IconSize::Sm)
                .tooltip(titlebar::tooltip(label, command, cx))
                .aria_label(label.to_owned())
        };

        let toggle = button(
            "dock-toggle".to_owned(),
            if open {
                icons::DOCK_COLLAPSE
            } else {
                icons::DOCK_EXPAND
            },
            if open {
                "Ocultar panel derecho"
            } else {
                "Mostrar panel derecho"
            },
            "dock.toggle",
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleDock), cx));

        let sections = PANELS.iter().map(|(panel, id, icon, label, command)| {
            let panel = *panel;
            let is_active = active == Some(panel);
            let this = cx.entity().downgrade();
            div()
                .relative()
                .flex()
                .justify_center()
                .w_full()
                .child(
                    button(format!("dock-{id}"), icon, label, command)
                        .when(is_active, |button| button.tone(Tone::Accent))
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.rail_select(panel, cx)).ok();
                        }),
                )
                .when(is_active, |this| {
                    // Barra de acento pegada al borde, como la fila activa.
                    this.child(
                        div()
                            .absolute()
                            .right_0()
                            .top(metrics.spacing_xs())
                            .bottom(metrics.spacing_xs())
                            .w(metrics.selection_bar())
                            .rounded(metrics.radius_full())
                            .bg(ui.accent),
                    )
                })
        });

        let settings = button(
            "dock-settings".to_owned(),
            icons::SETTINGS,
            "Ajustes",
            "settings.open",
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx));

        div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .h_full()
            .w(metrics.rail_width())
            .py(metrics.spacing_xs())
            .gap(metrics.spacing_xxs())
            .child(toggle)
            .child(
                div()
                    .w(metrics.rail_button() * 0.6)
                    .h(metrics.hairline())
                    .my(metrics.spacing_xxs())
                    .bg(ui.divider),
            )
            .children(sections)
            .child(div().flex_1())
            .child(settings)
            .into_any_element()
    }
}
