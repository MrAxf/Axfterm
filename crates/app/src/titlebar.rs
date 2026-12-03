//! Barra de título en tres zonas:
//!
//! - Izquierda, alineada con la sidebar: controles de ventana del lado
//!   izquierdo (semáforos de macOS, Linux configurado así), logo, nombre de la
//!   app, botón de la paleta y, pegado al borde de la sidebar, su toggle.
//! - Centro: «proyecto / terminal» de la pestaña enfocada; arrastra la ventana.
//! - Derecha, alineada con el panel derecho si está abierto: su toggle pegado
//!   a su borde izquierdo y los controles de ventana.
//!
//! Sin pestañas aquí: cada panel tiene su propia tira. Los ajustes y el
//! estado de los agentes viven en la barra de estado.

mod window_controls;

use axf_ui::components::{IconButton, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    WindowControlArea, div, svg,
};
use axf_ui::icons;
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};

use crate::actions::{OpenPalette, ToggleDock, ToggleSidebar};
use crate::keymap::ActiveKeymap;
use window_controls::Side;

/// Datos que pinta la barra.
#[derive(Debug)]
pub(crate) struct TitlebarState {
    /// Ancho de la sidebar si está visible: el bloque izquierdo lo ocupa
    /// entero para que el toggle caiga en su borde.
    pub(crate) sidebar_width: Option<Pixels>,
    /// Proyecto y terminal enfocados.
    pub(crate) context: Option<(String, String)>,
    /// Ancho del panel derecho si está abierto: el bloque derecho lo ocupa
    /// entero para que el toggle caiga en su borde izquierdo.
    pub(crate) dock_width: Option<Pixels>,
}

/// Pinta la barra.
pub(crate) fn render(data: TitlebarState, window: &Window, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .h(metrics.titlebar_height())
        .bg(ui.chrome)
        .child(left(data.sidebar_width, metrics, ui, window, cx))
        .child(center(data.context, metrics, ui))
        .child(right(data.dock_width, metrics, ui, window, cx))
        .into_any_element()
}

/// Tooltip con el primer atajo del comando, si lo tiene.
pub(crate) fn tooltip(label: &str, command: &str, cx: &App) -> String {
    match cx
        .try_global::<ActiveKeymap>()
        .and_then(|keymap| keymap.0.display_for(command))
        .and_then(|keys| keys.split(" · ").next().map(str::to_owned))
    {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    }
}

fn left(
    sidebar_width: Option<Pixels>,
    metrics: UiMetrics,
    ui: UiTokens,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let search = IconButton::new("title-search", icons::SEARCH)
        .size_px(metrics.titlebar_button())
        .icon_size(IconSize::Custom(metrics.titlebar_button_icon()))
        .tooltip(tooltip("Paleta de comandos", "palette.open", cx))
        .aria_label("Paleta de comandos")
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPalette), cx));
    let toggle = IconButton::new(
        "title-sidebar",
        if sidebar_width.is_some() {
            icons::SIDEBAR_COLLAPSE
        } else {
            icons::SIDEBAR_EXPAND
        },
    )
    .size_px(metrics.titlebar_button())
    .icon_size(IconSize::Custom(metrics.titlebar_button_icon()))
    .tooltip(tooltip("Barra lateral", "sidebar.toggle", cx))
    .aria_label("Barra lateral")
    .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx));

    let controls = window_controls::render(Side::Left, metrics, ui, window, cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .overflow_hidden()
        .when_some(sidebar_width, |this, width| this.w(width))
        .when(controls.is_none(), |this| {
            this.pl(metrics.titlebar_padding())
        })
        .pr(metrics.titlebar_padding())
        .gap(metrics.titlebar_gap())
        .children(controls)
        .child(
            svg()
                .path(icons::AXFTERM)
                .flex_shrink_0()
                .size(metrics.titlebar_icon())
                .text_color(ui.accent),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(metrics.titlebar_font_size())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.text)
                .child("Axfterm"),
        )
        .child(
            drag_area("title-drag-left")
                .flex_1()
                .min_w(metrics.titlebar_gap()),
        )
        // Paleta y toggle juntos, pegados al borde de la sidebar.
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(metrics.spacing_xxs())
                .child(search)
                .child(toggle),
        )
        .into_any_element()
}

fn center(context: Option<(String, String)>, metrics: UiMetrics, ui: UiTokens) -> AnyElement {
    let title = context.map(|(project, terminal)| {
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .max_w(metrics.titlebar_title_max())
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(metrics.titlebar_font_size())
            .child(div().flex_shrink_0().text_color(ui.subtle).child(project))
            .child(div().flex_shrink_0().text_color(ui.subtle).child("/"))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(ui.muted)
                    .child(terminal),
            )
    });
    drag_area("title-drag-center")
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_center()
        .px(metrics.titlebar_padding())
        .children(title)
        .into_any_element()
}

fn right(
    dock_width: Option<Pixels>,
    metrics: UiMetrics,
    ui: UiTokens,
    window: &Window,
    cx: &App,
) -> AnyElement {
    // Espejo del toggle de la sidebar: abre o cierra el panel derecho entero.
    let toggle = IconButton::new(
        "title-dock",
        if dock_width.is_some() {
            icons::DOCK_COLLAPSE
        } else {
            icons::DOCK_EXPAND
        },
    )
    .size_px(metrics.titlebar_button())
    .icon_size(IconSize::Custom(metrics.titlebar_button_icon()))
    .tooltip(tooltip("Panel derecho", "dock.toggle", cx))
    .aria_label("Panel derecho")
    .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleDock), cx));
    let controls = window_controls::render(Side::Right, metrics, ui, window, cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .overflow_hidden()
        .when_some(dock_width, |this, width| this.w(width))
        .pl(metrics.titlebar_padding())
        .gap(metrics.titlebar_gap())
        .when(controls.is_none(), |this| {
            this.pr(metrics.titlebar_padding())
        })
        .child(toggle)
        .child(
            drag_area("title-drag-right")
                .flex_1()
                .min_w(metrics.titlebar_gap()),
        )
        .children(controls)
        .into_any_element()
}

/// Zona que arrastra la ventana. En Windows la gestiona el SO por
/// `WindowControlArea`; en macOS y Linux la app es dueña del arrastre.
fn drag_area(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            axf_ui::gpui::base::GlobalState::suppress_text_selection(cx);
            if !cfg!(windows) {
                window.start_window_move();
            }
        })
        .when(!cfg!(windows), |this| {
            this.on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
        })
}
