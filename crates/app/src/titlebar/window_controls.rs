//! Controles de ventana por plataforma.
//!
//! - Windows: minimizar, maximizar y cerrar a la derecha; los clics los
//!   resuelve el SO por `WindowControlArea`.
//! - macOS: los semáforos los pinta el SO a la izquierda; aquí solo se reserva
//!   su hueco.
//! - Linux con decoraciones de cliente: los botones siguen la disposición del
//!   escritorio (`gtk-decoration-layout`), a izquierda, derecha o ambos lados.

use axf_ui::components::{IconButton, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window,
    WindowControlArea, div, svg,
};
use axf_ui::gpui::{Decorations, WindowButton};
use axf_ui::icons;
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::UiTokens;

use crate::actions::Quit;

/// Lado de la barra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

/// Controles de ventana de `side`, o `None` si ese lado no lleva ninguno.
pub(super) fn render(
    side: Side,
    metrics: UiMetrics,
    ui: UiTokens,
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    if cfg!(windows) {
        return (side == Side::Right).then(|| windows(metrics, ui, window.is_maximized()));
    }
    if cfg!(target_os = "macos") {
        // A pantalla completa el SO oculta los semáforos.
        return (side == Side::Left && !window.is_fullscreen()).then(|| {
            div()
                .flex_shrink_0()
                .w(metrics.titlebar_traffic_lights_width())
                .into_any_element()
        });
    }
    if !matches!(window.window_decorations(), Decorations::Client { .. }) {
        return None;
    }
    let layout = cx.button_layout();
    let buttons = match (side, layout) {
        (Side::Left, Some(layout)) => layout.left,
        (Side::Right, Some(layout)) => layout.right,
        (Side::Left, None) => [None; 3],
        (Side::Right, None) => [
            Some(WindowButton::Minimize),
            Some(WindowButton::Maximize),
            Some(WindowButton::Close),
        ],
    };
    let buttons: Vec<WindowButton> = buttons.into_iter().flatten().collect();
    (!buttons.is_empty()).then(|| client_side(&buttons, side, metrics, window.is_maximized()))
}

/// Botones pintados por la app (Linux con decoraciones de cliente).
fn client_side(
    buttons: &[WindowButton],
    side: Side,
    metrics: UiMetrics,
    maximized: bool,
) -> AnyElement {
    let padding = metrics.titlebar_padding();
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xxs())
        .when(side == Side::Left, |this| this.pl(padding))
        .when(side == Side::Right, |this| this.pr(padding))
        .children(buttons.iter().map(|button| {
            let (icon, label) = match button {
                WindowButton::Minimize => (icons::WINDOW_MINIMIZE, "Minimizar"),
                WindowButton::Maximize if maximized => (icons::DUPLICATE, "Restaurar"),
                WindowButton::Maximize => (icons::WINDOW_MAXIMIZE, "Maximizar"),
                WindowButton::Close => (icons::CLOSE, "Cerrar"),
            };
            let button = *button;
            IconButton::new(button.id(), icon)
                .size_px(metrics.titlebar_button())
                .icon_size(IconSize::Custom(metrics.titlebar_control_icon()))
                .aria_label(label)
                .on_click(move |_, window, cx| match button {
                    WindowButton::Minimize => window.minimize_window(),
                    WindowButton::Maximize => window.zoom_window(),
                    // Cerrar guarda la sesión igual que salir.
                    WindowButton::Close => window.dispatch_action(Box::new(Quit), cx),
                })
        }))
        .into_any_element()
}

fn windows(metrics: UiMetrics, ui: UiTokens, maximized: bool) -> AnyElement {
    let maximize = if maximized {
        icons::DUPLICATE
    } else {
        icons::WINDOW_MAXIMIZE
    };
    div()
        .flex()
        .h_full()
        .flex_shrink_0()
        .child(windows_control(
            metrics,
            ui,
            "title-min",
            icons::WINDOW_MINIMIZE,
            WindowControlArea::Min,
            false,
        ))
        .child(windows_control(
            metrics,
            ui,
            "title-max",
            maximize,
            WindowControlArea::Max,
            false,
        ))
        .child(windows_control(
            metrics,
            ui,
            "title-close",
            icons::CLOSE,
            WindowControlArea::Close,
            true,
        ))
        .into_any_element()
}

fn windows_control(
    metrics: UiMetrics,
    ui: UiTokens,
    id: &'static str,
    icon: &'static str,
    area: WindowControlArea,
    destructive: bool,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(metrics.titlebar_control_width())
        .h_full()
        .window_control_area(area)
        .hover(move |this| {
            if destructive {
                this.bg(ui.danger.opacity(0.2))
            } else {
                this.bg(ui.chrome_hover)
            }
        })
        .child(
            svg()
                .path(icon)
                .size(metrics.titlebar_control_icon())
                .text_color(ui.muted),
        )
        .into_any_element()
}
