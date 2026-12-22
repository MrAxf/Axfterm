//! Empty state accionable.

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use crate::theme;

use super::icon::{Icon, IconSize};

/// Estado vacío con icono, mensaje y una acción primaria.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct EmptyState {
    icon: &'static str,
    title: SharedString,
    description: SharedString,
    action: Option<AnyElement>,
    compact: bool,
    ring: bool,
    danger: bool,
}

impl EmptyState {
    /// Crea un empty state.
    pub fn new(
        icon: &'static str,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        Self {
            icon,
            title: title.into(),
            description: description.into(),
            action: None,
            compact: false,
            ring: false,
            danger: false,
        }
    }

    /// Variante compacta para regiones pequeñas: sin fondo de página ni alto completo.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Variante de los paneles laterales: icono dentro de un anillo, título y
    /// descripción centrados, sin fondo de página.
    pub fn ring(mut self) -> Self {
        self.ring = true;
        self.compact = true;
        self
    }

    /// Anillo en tono de peligro (errores).
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Acción principal.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let mut root = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(if self.compact {
                metrics.spacing_sm()
            } else {
                metrics.spacing_md()
            })
            .text_color(ui.muted)
            // Margen lateral: en regiones estrechas (paneles laterales) el
            // texto no debe tocar los bordes.
            .px(metrics.spacing_lg())
            .when(self.compact, |this| this.py(metrics.spacing_md()));
        if !self.compact {
            root = root.size_full().bg(ui.background);
        }

        let title = div()
            .text_size(if self.compact {
                metrics.text_base()
            } else {
                metrics.text_title()
            })
            .font_weight(metrics.title_weight())
            .text_color(ui.text)
            .child(self.title.clone());

        let root = if self.ring {
            let (ring_bg, ring_fg) = if self.danger {
                (ui.danger_soft, ui.danger)
            } else {
                (ui.ghost_hover, ui.subtle)
            };
            root.flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(metrics.control_height_md() * 1.25)
                        .mb(metrics.spacing_xxs())
                        .rounded(metrics.radius_full())
                        .bg(ring_bg)
                        .child(Icon::new(self.icon).size(IconSize::Lg).color(ring_fg)),
                )
                .child(title)
        } else if self.compact {
            // Fila de una sola línea: el icono no compite con el texto y el
            // estado vacío cabe incluso a 200 % de escala.
            root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .child(Icon::new(self.icon).size(IconSize::Sm).color(ui.muted))
                    .child(title),
            )
        } else {
            root.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(metrics.icon_xl() * 2.0)
                    .rounded(metrics.radius_lg())
                    .border_1()
                    .border_color(ui.border)
                    .bg(ui.surface)
                    .child(Icon::new(self.icon).size(IconSize::Xl).color(ui.accent)),
            )
            .child(title)
        };

        root.child(
            div()
                .max_w(metrics.prose_width())
                .text_center()
                .text_size(metrics.text_sm())
                .child(self.description.clone()),
        )
        .when_some(self.action, |this, action| this.child(action))
    }
}
