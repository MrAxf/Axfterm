//! Superficies del lenguaje visual de capas.
//!
//! - **Chrome**: barra de título, barra de estado y canal entre paneles
//!   (`ui.chrome`).
//! - **Laterales**: sidebar y panel derecho son tarjetas (`ui.sidebar`, más
//!   claras que el chrome) con el mismo radio, borde y hueco que los paneles;
//!   sus raíles de iconos van sobre el chrome.
//! - **Lienzo**: cada panel es una tarjeta con el fondo de la terminal, borde
//!   fino y sombra corta; el enfocado suma anillo y halo de acento.
//! - **Elevado**: paleta, menús, diálogos y avisos, con sombra profunda.
//!
//! Son extensiones de [`Styled`] para no repetir fondo, borde, radio y sombra
//! en cada vista.

use crate::gpui::Styled;
use crate::metrics::UiMetrics;
use crate::theme::UiTokens;

/// Estilos de superficie para cualquier elemento.
pub trait SurfaceExt: Styled + Sized {
    /// Tarjeta de lienzo (panel). `ring` pinta el anillo y el halo de foco.
    fn canvas_surface(self, ui: UiTokens, metrics: UiMetrics, ring: bool) -> Self {
        let mut shadows = metrics.elevation_canvas(ui.shadow);
        if ring {
            shadows.push(metrics.focus_glow(ui.glow));
        }
        self.bg(ui.background)
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(if ring {
                ui.accent_muted
            } else {
                ui.chrome_border
            })
            .shadow(shadows)
    }

    /// Tarjeta lateral (sidebar y panel derecho): plana, con el radio y el
    /// borde de los paneles.
    fn side_surface(self, ui: UiTokens, metrics: UiMetrics) -> Self {
        self.bg(ui.sidebar)
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(ui.chrome_border)
    }

    /// Tarjeta elevada (overlays).
    fn overlay_surface(self, ui: UiTokens, metrics: UiMetrics) -> Self {
        self.bg(ui.surface_raised)
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(ui.border_strong.opacity(0.7))
            .shadow(metrics.elevation_overlay(ui.shadow))
    }

    /// Tarjeta discreta sobre el chrome (agentes en la sidebar).
    fn inset_surface(self, ui: UiTokens, metrics: UiMetrics) -> Self {
        self.bg(ui.background.opacity(0.55))
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(ui.chrome_border.opacity(0.7))
    }
}

impl<T: Styled + Sized> SurfaceExt for T {}
