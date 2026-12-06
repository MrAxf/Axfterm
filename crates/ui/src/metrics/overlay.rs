//! Anchos de diálogos, tarjetas y bloques de texto.
//!
//! Igual que el resto de métricas, se expresan en unidades del tamaño base:
//! un diálogo crece con la fuente y la escala.

use crate::gpui::{Pixels, px};

use super::UiMetrics;

impl UiMetrics {
    /// Ancho por defecto de un diálogo modal.
    pub fn dialog_width(self) -> Pixels {
        px(self.unit() * 34.0)
    }

    /// Ancho de un diálogo breve (renombrar, confirmar un cierre).
    pub fn dialog_width_sm(self) -> Pixels {
        px(self.unit() * 29.0)
    }

    /// Ancho máximo de un párrafo explicativo (estados vacíos).
    pub fn prose_width(self) -> Pixels {
        px(self.unit() * 26.0)
    }

    /// Ancho de una tarjeta de perfil en la bienvenida.
    pub fn welcome_card_width(self) -> Pixels {
        px(self.unit() * 12.5)
    }

    /// Ancho máximo de la lista de atajos de la bienvenida: dos tarjetas de
    /// perfil y su separación.
    pub fn welcome_shortcuts_width(self) -> Pixels {
        px(self.unit() * 25.5)
    }
}

#[cfg(test)]
mod tests {
    use super::UiMetrics;

    #[test]
    fn dialog_widths_keep_their_order_and_scale() {
        let small = UiMetrics::scaled(12.0, 1.0, 1.0);
        let large = UiMetrics::scaled(18.0, 1.0, 1.0);
        assert!(small.dialog_width_sm() < small.dialog_width());
        assert!(large.dialog_width() > small.dialog_width());
        assert!(small.welcome_card_width() * 2.0 < small.welcome_shortcuts_width());
    }
}
