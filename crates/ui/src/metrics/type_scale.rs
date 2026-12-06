//! Escala tipográfica de la UI.
//!
//! Seis pasos con nombre, todos relativos al tamaño base. Las vistas eligen
//! un paso en vez de multiplicar `font_size` a mano, así la jerarquía es la
//! misma en toda la app y crece entera al cambiar la fuente o la escala.

use crate::gpui::{FontWeight, Pixels, px};

use super::UiMetrics;

impl UiMetrics {
    /// Metadatos mínimos: pastillas, teclas, tooltips y pistas.
    pub fn text_xs(self) -> Pixels {
        px(self.unit() * 0.75)
    }

    /// Detalle bajo un título (subtítulos de filas, descripciones).
    pub fn text_sm(self) -> Pixels {
        px(self.unit() * 0.8125)
    }

    /// Texto secundario de filas y controles compactos.
    pub fn text_md(self) -> Pixels {
        px(self.unit() * 0.875)
    }

    /// Texto base de la UI.
    pub fn text_base(self) -> Pixels {
        px(self.unit())
    }

    /// Títulos de diálogos, secciones y estados vacíos.
    pub fn text_title(self) -> Pixels {
        px(self.unit() * 1.0625)
    }

    /// Titular de la bienvenida.
    pub fn text_display(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Peso de [`Self::text_title`]: todos los títulos pesan igual.
    pub const fn title_weight(self) -> FontWeight {
        FontWeight::SEMIBOLD
    }
}

#[cfg(test)]
mod tests {
    use super::UiMetrics;

    #[test]
    fn type_scale_is_strictly_increasing() {
        let metrics = UiMetrics::scaled(14.0, 1.0, 1.0);
        let steps = [
            metrics.text_xs(),
            metrics.text_sm(),
            metrics.text_md(),
            metrics.text_base(),
            metrics.text_title(),
            metrics.text_display(),
        ];
        assert!(steps.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(metrics.text_base(), metrics.font_size);
    }
}
