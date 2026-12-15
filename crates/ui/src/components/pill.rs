//! Píldoras de estado: color, icono y texto, nunca solo color.

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use crate::theme;

use super::Tone;
use super::icon::{Icon, IconSize};
use super::status::TabStatus;

/// Píldora con tono y contenido.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct Pill {
    label: SharedString,
    tone: Tone,
    icon: Option<&'static str>,
}

impl Pill {
    /// Crea una píldora.
    pub fn new(label: impl Into<SharedString>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            tone,
            icon: None,
        }
    }

    /// Icono a la izquierda.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl RenderOnce for Pill {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let color = self.tone.color(ui);
        // Si el contenedor la estrecha, la etiqueta se recorta con «…».
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .min_w_0()
            .max_w_full()
            .h(metrics.control_height_xs())
            .px(metrics.spacing_xs())
            .rounded(metrics.radius_full())
            .bg(color.opacity(0.18))
            .text_color(ui.text)
            .text_size(metrics.text_xs())
            .when_some(self.icon, |this, icon| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .child(Icon::new(icon).size(IconSize::Xs).color(color)),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(self.label.clone()),
            )
    }
}

/// Píldora de estado con etiqueta e icono.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct StatusPill {
    status: TabStatus,
}

impl StatusPill {
    /// Crea la píldora de un estado.
    pub fn new(status: TabStatus) -> Self {
        Self { status }
    }

    /// Estado representado.
    pub fn status(&self) -> TabStatus {
        self.status
    }
}

impl RenderOnce for StatusPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        Pill::new(self.status.label(), self.status.tone())
            .icon(self.status.icon())
            .render(window, cx)
    }
}
