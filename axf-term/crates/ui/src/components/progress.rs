//! Barra de progreso fina (2 px a 14 px) para agentes y tareas.

use crate::gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, relative};
use crate::theme;

use super::Tone;

/// Barra de progreso determinada (0–100).
#[derive(IntoElement, Clone, Copy, Debug)]
pub struct ProgressBar {
    value: u8,
    tone: Tone,
}

impl ProgressBar {
    /// Crea una barra con el porcentaje dado (se recorta a 100).
    pub fn new(value: u8) -> Self {
        Self {
            value: value.min(100),
            tone: Tone::Accent,
        }
    }

    /// Tono del relleno.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Fracción 0–1 del relleno.
    pub fn fraction(self) -> f32 {
        f32::from(self.value) / 100.0
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let color = self.tone.color(ui);
        div()
            .w_full()
            .h(metrics.progress_height())
            .rounded(metrics.radius_full())
            .bg(color.opacity(0.18))
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(relative(self.fraction()))
                    .rounded(metrics.radius_full())
                    .bg(color),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_is_clamped_and_maps_to_a_fraction() {
        assert_eq!(ProgressBar::new(250).fraction(), 1.0);
        assert_eq!(ProgressBar::new(50).fraction(), 0.5);
        assert_eq!(ProgressBar::new(0).fraction(), 0.0);
    }
}
