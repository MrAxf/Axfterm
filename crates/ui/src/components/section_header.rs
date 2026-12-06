//! Encabezado de sección: «Proyectos», «Archivos», «Terminales»…
//!
//! En tipo oración, seminegrita y color secundario: marca la sección sin
//! gritar y se lee con la misma fuente que el resto de la UI. Todas las
//! vistas usan este componente para que la jerarquía sea una sola.

use crate::gpui::{
    App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use crate::theme;

/// Encabezado de una sección de lista o panel.
#[derive(Debug, IntoElement)]
pub struct SectionHeader {
    label: SharedString,
}

impl SectionHeader {
    /// Crea el encabezado; `label` va en tipo oración.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        div()
            .flex_shrink_0()
            .whitespace_nowrap()
            .text_size(state.metrics.text_sm())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(state.theme.ui.muted)
            .child(self.label)
    }
}
