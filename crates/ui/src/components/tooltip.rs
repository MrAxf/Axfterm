//! Tooltip nativo de GPUI con el estilo de Axfterm.

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div,
};
use crate::theme;

use super::kbd::Kbd;

/// Burbuja de tooltip.
///
/// Es pública para que la galería del sistema de diseño pueda mostrarla sin
/// depender de un hover real.
#[derive(Clone, Debug)]
pub struct TooltipBubble {
    text: SharedString,
    keys: Option<SharedString>,
}

impl TooltipBubble {
    /// Crea una burbuja con el texto dado.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            keys: None,
        }
    }

    /// Añade el atajo como tecla a la derecha del texto.
    pub fn keys(mut self, keys: Option<SharedString>) -> Self {
        self.keys = keys;
        self
    }
}

impl Render for TooltipBubble {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let keys = self.keys.clone();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_sm())
            .border_1()
            .border_color(ui.border)
            .bg(ui.surface_raised)
            .text_color(ui.text)
            .text_size(metrics.text_xs())
            .child(self.text.clone())
            .when_some(keys, |this, keys| this.child(Kbd::new(keys)))
    }
}

/// Constructor de tooltip para `Interactivity::tooltip`.
pub fn text_tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| {
        let text = text.clone();
        cx.new(|_| TooltipBubble::new(text)).into()
    }
}

/// Tooltip con texto y, si lo hay, el atajo como tecla.
pub fn key_tooltip(
    text: impl Into<SharedString>,
    keys: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| {
        let bubble = TooltipBubble::new(text.clone()).keys(keys.clone());
        cx.new(|_| bubble).into()
    }
}
