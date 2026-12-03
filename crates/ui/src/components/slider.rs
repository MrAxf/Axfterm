//! Slider proyectado de gpui-kit con la altura y los colores de Axfterm.
//!
//! El estado (`SliderState`) lo crea la vista con su rango y paso; este
//! componente solo lo pinta. El teclado (flechas, RePág/AvPág, Inicio/Fin)
//! lo aporta gpui-kit y emite `SliderEvent::Release` en cada paso.

use crate::gpui::component::slider::{Slider, SliderState};
use crate::gpui::{
    App, Entity, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window,
    div,
};
use crate::theme;

use super::ControlSize;

/// Slider horizontal de ancho completo.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "la entidad del estado no deriva Debug"
)]
pub struct SliderField {
    state: Entity<SliderState>,
    accessibility_label: SharedString,
    disabled: bool,
}

impl SliderField {
    /// Crea un slider para un estado y con su nombre accesible.
    pub fn new(state: &Entity<SliderState>, label: impl Into<SharedString>) -> Self {
        Self {
            state: state.clone(),
            accessibility_label: label.into(),
            disabled: false,
        }
    }

    /// Deshabilita la interacción.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for SliderField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .items_center()
            .w_full()
            .h(ControlSize::Sm.height(metrics))
            .child(
                Slider::new(&self.state)
                    .horizontal()
                    .w_full()
                    .bg(ui.accent)
                    .disabled(self.disabled)
                    .accessibility_label(self.accessibility_label),
            )
    }
}
