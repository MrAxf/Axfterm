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

    /// Ancho del asistente de commit (rejilla de tipos y vista previa).
    pub fn commit_dialog_width(self) -> Pixels {
        px(self.unit() * 42.0)
    }

    /// Ancho de la columna del ámbito y de los tokens de footer.
    pub fn commit_token_width(self) -> Pixels {
        px(self.unit() * 11.0)
    }

    /// Alto máximo de la vista previa del mensaje de commit.
    pub fn commit_preview_height(self) -> Pixels {
        px(self.unit() * 9.0)
    }

    /// Alto máximo de una lista dentro de un diálogo (hosts SSH).
    pub fn dialog_list_max_height(self) -> Pixels {
        px(self.unit() * 14.0)
    }

    /// Ancho de la barra de búsqueda de una terminal.
    pub fn find_bar_width(self) -> Pixels {
        px(self.unit() * 22.0)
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

    /// Ancho base de la columna de atajos de la bienvenida: lo que necesita
    /// la etiqueta más larga con su tecla. Junto a la de proyectos cabe en
    /// el contenido; si el panel es más estrecho, las columnas se apilan.
    pub fn welcome_shortcuts_basis(self) -> Pixels {
        px(self.unit() * 21.5)
    }

    /// Alto del logotipo de la bienvenida; el ancho sale de
    /// [`Self::WELCOME_LOGO_ASPECT`].
    pub fn welcome_logo_height(self) -> Pixels {
        px(self.unit() * 2.25)
    }

    /// Ancho del logotipo de la bienvenida.
    pub fn welcome_logo_width(self) -> Pixels {
        self.welcome_logo_height() * Self::WELCOME_LOGO_ASPECT
    }

    /// Proporción ancho/alto del viewBox del logotipo (656 × 84).
    pub const WELCOME_LOGO_ASPECT: f32 = 656.0 / 84.0;

    /// Difuminado del halo de acento detrás del logotipo.
    pub fn welcome_halo_blur(self) -> Pixels {
        px(self.unit() * 4.0)
    }

    /// Alto de la banda en degradado del fondo de la bienvenida.
    pub fn welcome_backdrop_height(self) -> Pixels {
        px(self.unit() * 18.0)
    }

    /// Ancho de una tarjeta de agente en la bienvenida: caben cinco en una
    /// fila del contenido.
    pub fn welcome_agent_card_width(self) -> Pixels {
        px(self.unit() * 6.75)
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
        assert!(small.welcome_logo_width() < small.welcome_width());
        assert!(small.welcome_agent_card_width() < small.welcome_card_width());
        let content = small.welcome_width() - small.spacing_xl() * 2.0;
        assert!(
            small.welcome_card_width() + small.spacing_xxl() + small.welcome_shortcuts_basis()
                <= content
        );
        assert!(small.welcome_agent_card_width() * 5.0 + small.spacing_sm() * 4.0 <= content);
    }
}
