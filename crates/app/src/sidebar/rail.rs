//! Sidebar plegada: un raíl estrecho con el botón que la despliega y la lupa
//! que abre la paleta de comandos. Mismas medidas que el raíl derecho.

use axf_ui::components::{IconButton, IconSize};
use axf_ui::gpui::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, div};
use axf_ui::{icons, theme};

use crate::actions::{OpenPalette, ToggleSidebar};
use crate::titlebar;

/// Pinta el raíl.
pub(super) fn render(cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let button = |id: &'static str, icon: &'static str, label: &'static str, command: &str| {
        IconButton::new(id, icon)
            .size_px(metrics.rail_button())
            .icon_size(IconSize::Sm)
            .tooltip(titlebar::tooltip(label, command, cx))
            .aria_label(label)
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics.spacing_xxs())
        .size_full()
        .pt(metrics.spacing_xs())
        .child(
            button(
                "sidebar-expand",
                icons::SIDEBAR_EXPAND,
                "Mostrar barra lateral",
                "sidebar.toggle",
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx)),
        )
        .child(
            button(
                "sidebar-rail-search",
                icons::SEARCH,
                "Buscar",
                "palette.open",
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPalette), cx)),
        )
        .into_any_element()
}
