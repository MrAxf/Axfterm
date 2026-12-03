//! Barra de título en tres zonas:
//!
//! - Izquierda, alineada con la sidebar: controles de ventana del lado
//!   izquierdo (semáforos de macOS, Linux configurado así), logo, nombre de la
//!   app, botón de la paleta y, pegado al borde de la sidebar, su toggle.
//! - Centro: «proyecto / terminal» de la pestaña enfocada; arrastra la ventana.
//! - Derecha: agentes que piden atención, ajustes y controles de ventana.
//!
//! Sin pestañas aquí: cada panel tiene su propia tira.

mod window_controls;

use axf_agents::AgentState;
use axf_ui::components::{IconButton, IconSize, StatusDot};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{Animation, AnimationExt as _, ease_out_quint};
use axf_ui::gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    WindowControlArea, div, svg,
};
use axf_ui::icons;
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};

use crate::actions::{NextAttention, OpenPalette, OpenSettings, ToggleSidebar};
use crate::keymap::ActiveKeymap;
use crate::tab_info;
use window_controls::Side;

/// Datos que pinta la barra.
#[derive(Debug)]
pub(crate) struct TitlebarState {
    /// Ancho de la sidebar si está visible: el bloque izquierdo lo ocupa
    /// entero para que el toggle caiga en su borde.
    pub(crate) sidebar_width: Option<Pixels>,
    /// Estado de agente más urgente y cuántas pestañas lo comparten.
    pub(crate) alerts: Option<(AgentState, usize)>,
    /// Proyecto y terminal enfocados.
    pub(crate) context: Option<(String, String)>,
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
        .child(right(data.alerts, metrics, ui, window, cx))
        .into_any_element()
}

/// Tooltip con el primer atajo del comando, si lo tiene.
fn tooltip(label: &str, command: &str, cx: &App) -> String {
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
    alerts: Option<(AgentState, usize)>,
    metrics: UiMetrics,
    ui: UiTokens,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let settings = IconButton::new("title-settings", icons::SETTINGS)
        .size_px(metrics.titlebar_button())
        .icon_size(IconSize::Custom(metrics.titlebar_button_icon()))
        .tooltip(tooltip("Ajustes", "settings.open", cx))
        .aria_label("Ajustes")
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx));
    let controls = window_controls::render(Side::Right, metrics, ui, window, cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .gap(metrics.titlebar_gap())
        .when(controls.is_none(), |this| {
            this.pr(metrics.titlebar_padding())
        })
        .children(alerts.map(|(state, count)| alerts_pill(state, count, metrics, ui)))
        .child(settings)
        .children(controls)
        .into_any_element()
}

/// Píldora con el estado de agente más urgente; un clic salta a la siguiente.
fn alerts_pill(state: AgentState, count: usize, metrics: UiMetrics, ui: UiTokens) -> AnyElement {
    let status = tab_info::agent_status(state);
    let tone = status.color(ui);
    let label = match state {
        AgentState::NeedsAttention => format!("{count} esperando"),
        AgentState::Error => format!("{count} con error"),
        _ => format!("{count} terminado{}", if count == 1 { "" } else { "s" }),
    };
    div()
        .id("title-alerts")
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .h(metrics.titlebar_button() - metrics.spacing_xs())
        .px(metrics.spacing_sm())
        .rounded(metrics.radius_full())
        .bg(tone.opacity(0.14))
        .border_1()
        .border_color(tone.opacity(0.35))
        .cursor_pointer()
        .hover(move |this| this.bg(tone.opacity(0.24)))
        .on_click(|_, window, cx| window.dispatch_action(Box::new(NextAttention), cx))
        .child(StatusDot::new(status))
        .child(
            div()
                .text_size(metrics.titlebar_font_size())
                .text_color(ui.text)
                .child(label),
        )
        .with_animation(
            ("title-alerts-in", count),
            Animation::new(metrics.motion_base()).with_easing(ease_out_quint()),
            |this, delta| this.opacity(delta),
        )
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
