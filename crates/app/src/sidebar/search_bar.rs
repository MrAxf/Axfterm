//! Primera línea de la sidebar desplegada: el botón que la pliega y un
//! «buscador» que en realidad es un botón: abre la paleta de comandos, donde
//! vive la búsqueda de terminales y acciones.

use axf_ui::components::{IconButton, IconSize, Kbd};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use crate::actions::{OpenPalette, ToggleSidebar};
use crate::titlebar;

/// Pinta la línea: toggle + buscador.
pub(super) fn render(cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let toggle = IconButton::new("sidebar-collapse", icons::SIDEBAR_COLLAPSE)
        .size_px(metrics.rail_button())
        .icon_size(IconSize::Sm)
        .tooltip(titlebar::tooltip(
            "Ocultar barra lateral",
            "sidebar.toggle",
            cx,
        ))
        .aria_label("Ocultar barra lateral")
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx));
    let keys = titlebar::shortcut("palette.open", cx);
    let search = div()
        .id("sidebar-search")
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .gap(metrics.spacing_xs())
        .h(metrics.rail_button())
        .pl(metrics.spacing_sm())
        .pr(metrics.spacing_xxs())
        .rounded(metrics.radius_md())
        .border_1()
        .border_color(ui.divider)
        .bg(ui.ghost_hover)
        .cursor_pointer()
        .hover(move |this| this.bg(ui.ghost_active).border_color(ui.border))
        .text_size(metrics.text_sm())
        .text_color(ui.subtle)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPalette), cx))
        .child(
            axf_ui::components::Icon::new(icons::SEARCH)
                .size(IconSize::Sm)
                .color(ui.subtle),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child("Buscar…"),
        )
        .when_some(keys, |this, keys| this.child(Kbd::new(keys)));
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xs())
        .px(metrics.spacing_xs())
        .pt(metrics.spacing_xs())
        .child(toggle)
        .child(search)
        .into_any_element()
}
