//! Traducción entre la ventana GPUI y el [`WindowState`] de la sesión.
//!
//! Al cerrar se guarda el tamaño restaurado, si estaba maximizada y el uuid
//! del monitor (el `DisplayId` cambia entre arranques). Al abrir se busca ese
//! monitor y se ajusta el rectángulo a su área visible para que ninguna parte
//! de la ventana, barra superior incluida, quede fuera de la pantalla.

use std::rc::Rc;

use axf_ui::gpui::{
    App, Bounds, DisplayId, Pixels, PlatformDisplay, Size, Window, WindowBounds, point, px, size,
};
use axf_workspace::{Rect, WindowState, fit_rect};

/// Tamaño mínimo de la ventana.
pub(crate) const MIN_SIZE: (f32, f32) = (720.0, 480.0);

/// Tamaño mínimo como `Size` de GPUI.
pub(crate) fn min_size() -> Size<Pixels> {
    size(px(MIN_SIZE.0), px(MIN_SIZE.1))
}

/// Estado actual de la ventana para guardarlo en la sesión.
pub(crate) fn capture(window: &Window, cx: &App) -> Option<WindowState> {
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Maximized(bounds) => (bounds, true),
        // Sin acción de pantalla completa: se recuerda como ventana normal.
        WindowBounds::Windowed(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, false),
    };
    let state = WindowState {
        x: bounds.origin.x.as_f32(),
        y: bounds.origin.y.as_f32(),
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
        maximized,
        display: window
            .display(cx)
            .and_then(|display| display.uuid().ok())
            .map(|uuid| uuid.to_string()),
    };
    state.rect().map(|_| state)
}

/// Bounds y monitor con los que abrir la ventana. Sin estado guardado
/// válido, centrada en el monitor principal con `default_size`.
pub(crate) fn initial_bounds(
    saved: Option<&WindowState>,
    default_size: Size<Pixels>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let restored = saved.and_then(|state| {
        let rect = state.rect()?;
        let display = pick_display(state, rect, cx)?;
        let fitted = fit_rect(
            rect,
            to_rect(display.visible_bounds()),
            MIN_SIZE.0,
            MIN_SIZE.1,
        );
        let bounds = to_bounds(fitted);
        let bounds = if state.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        };
        Some((bounds, Some(display.id())))
    });
    restored.unwrap_or_else(|| {
        (
            WindowBounds::Windowed(Bounds::centered(None, default_size, cx)),
            None,
        )
    })
}

/// Monitor guardado; si ya no está, el que contiene el centro de la ventana;
/// si ninguno, el principal.
fn pick_display(state: &WindowState, rect: Rect, cx: &App) -> Option<Rc<dyn PlatformDisplay>> {
    let displays = cx.displays();
    let by_uuid = state.display.as_deref().and_then(|wanted| {
        displays
            .iter()
            .find(|display| display.uuid().is_ok_and(|uuid| uuid.to_string() == wanted))
    });
    let center = point(px(rect.x + rect.w / 2.0), px(rect.y + rect.h / 2.0));
    by_uuid
        .or_else(|| {
            displays
                .iter()
                .find(|display| display.bounds().contains(&center))
        })
        .cloned()
        .or_else(|| cx.primary_display())
}

fn to_rect(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        x: bounds.origin.x.as_f32(),
        y: bounds.origin.y.as_f32(),
        w: bounds.size.width.as_f32(),
        h: bounds.size.height.as_f32(),
    }
}

fn to_bounds(rect: Rect) -> Bounds<Pixels> {
    Bounds::new(point(px(rect.x), px(rect.y)), size(px(rect.w), px(rect.h)))
}
