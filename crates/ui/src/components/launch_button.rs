//! Botón de lanzamiento de un agente: icono de marca a color y, si se conoce,
//! un anillo con la cuota consumida de la suscripción.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use crate::brand;
use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    App, Bounds, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, PathBuilder, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point,
};
use crate::theme;

use super::tooltip::text_tooltip;
use super::{ClickHandler, ControlSize, IconSize, ProfileIcon, ProfileIconSource, Tone};

/// A partir de este consumo el anillo avisa.
const WARNING_AT: f32 = 0.8;
/// A partir de este consumo el anillo es crítico.
const DANGER_AT: f32 = 0.95;

/// Tono del anillo según la fracción consumida.
pub fn quota_tone(used: f32) -> Tone {
    if used >= DANGER_AT {
        Tone::Danger
    } else if used >= WARNING_AT {
        Tone::Warning
    } else {
        Tone::Accent
    }
}

/// Botón cuadrado con el icono de un agente.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct LaunchButton {
    id: ElementId,
    icon: &'static str,
    tooltip: Option<SharedString>,
    quota: Option<f32>,
    size: ControlSize,
    diameter: Option<Pixels>,
    on_click: Option<ClickHandler>,
}

impl LaunchButton {
    /// Crea el botón con el asset de icono dado.
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            tooltip: None,
            quota: None,
            size: ControlSize::Md,
            diameter: None,
            on_click: None,
        }
    }

    /// Texto del tooltip.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Fracción consumida (0–1); `None` oculta el anillo.
    pub fn quota(mut self, used: Option<f32>) -> Self {
        self.quota = used.map(|used| used.clamp(0.0, 1.0));
        self
    }

    /// Altura del control.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Lado del botón, si no es la altura del control; el icono sigue el
    /// tamaño del control.
    pub fn diameter(mut self, diameter: Pixels) -> Self {
        self.diameter = Some(diameter);
        self
    }

    /// Acción al pulsar.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for LaunchButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let side = self.diameter.unwrap_or_else(|| self.size.height(metrics));
        let stroke = metrics.quota_ring_width();
        let color = brand::icon_color(self.icon, ui.text);
        let ring = self.quota.map(|used| {
            let fill = quota_tone(used).color(ui);
            let track = ui.text.opacity(0.12);
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint_ring(bounds, stroke, used, track, fill, window),
            )
            .absolute()
            .size_full()
        });
        let on_click = self.on_click.clone();
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(side)
            // Redondo: el hover casa con el anillo de cuota.
            .rounded(metrics.radius_full())
            .cursor_pointer()
            .hover(move |this| this.bg(ui.ghost_hover))
            .active(move |this| this.bg(ui.ghost_active))
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(self.icon))
                    .size(IconSize::Custom(self.size.icon(metrics)))
                    .color(color),
            )
            .children(ring)
            .when_some(self.tooltip, |this, text| this.tooltip(text_tooltip(text)))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                })
            })
    }
}

/// Pinta la pista completa y el arco consumido, en sentido horario desde
/// las 12.
fn paint_ring(
    bounds: Bounds<Pixels>,
    stroke: Pixels,
    used: f32,
    track: Hsla,
    fill: Hsla,
    window: &mut Window,
) {
    let center = bounds.center();
    let radius = (bounds.size.width.min(bounds.size.height) - stroke) / 2.0;
    if radius <= Pixels::ZERO {
        return;
    }
    let at = |fraction: f32| {
        let angle = fraction * TAU - FRAC_PI_2;
        point(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        )
    };
    let radii = point(radius, radius);
    let arc = |from: f32, to: f32| {
        let mut path = PathBuilder::stroke(stroke);
        path.move_to(at(from));
        // Un arco SVG no cierra un círculo completo: se parte en tramos de
        // media vuelta como máximo.
        let mut start = from;
        while start < to {
            let end = (start + 0.5).min(to);
            path.arc_to(radii, Pixels::ZERO, false, true, at(end));
            start = end;
        }
        path.build().ok()
    };
    if let Some(path) = arc(0.0, 1.0) {
        window.paint_path(path, track);
    }
    if used > 0.0
        && let Some(path) = arc(0.0, used)
    {
        window.paint_path(path, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_follows_thresholds() {
        assert_eq!(quota_tone(0.1), Tone::Accent);
        assert_eq!(quota_tone(0.8), Tone::Warning);
        assert_eq!(quota_tone(0.97), Tone::Danger);
    }
}
