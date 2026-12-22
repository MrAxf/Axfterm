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

    /// Columnas de tarjetas de la bienvenida en un panel de ancho `pane`.
    pub fn welcome_columns(self, pane: Pixels) -> u16 {
        if pane >= px(self.unit() * 44.0) {
            3
        } else if pane >= px(self.unit() * 30.0) {
            2
        } else {
            1
        }
    }

    /// `true` si el panel es estrecho para el proyecto y su botón en una
    /// fila (o los tres orígenes del primer proyecto): se apilan.
    pub fn welcome_stacked(self, pane: Pixels) -> bool {
        pane < px(self.unit() * 40.0)
    }

    /// Alto mínimo de una tarjeta de la bienvenida.
    pub fn welcome_tile_height(self) -> Pixels {
        px(self.unit() * 3.25)
    }

    /// Alto del botón «Nueva terminal» de la bienvenida.
    pub fn welcome_button_height(self) -> Pixels {
        px(self.unit() * 2.5)
    }

    /// Ancho del logotipo de la bienvenida (`large`: la primera vez).
    pub fn welcome_logo_width(self, large: bool) -> Pixels {
        px(self.unit() * if large { 18.0 } else { 13.0 })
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
    use crate::gpui::px;

    #[test]
    fn dialog_widths_keep_their_order_and_scale() {
        let small = UiMetrics::scaled(12.0, 1.0, 1.0);
        let large = UiMetrics::scaled(18.0, 1.0, 1.0);
        assert!(small.dialog_width_sm() < small.dialog_width());
        assert!(large.dialog_width() > small.dialog_width());
    }

    #[test]
    fn welcome_grid_follows_the_pane_width() {
        let metrics = UiMetrics::scaled(14.0, 1.0, 1.0);
        let columns = |units: f32| metrics.welcome_columns(px(14.0 * units));
        assert_eq!((columns(20.0), columns(35.0), columns(60.0)), (1, 2, 3));
        assert!(metrics.welcome_stacked(px(14.0 * 30.0)));
        assert!(!metrics.welcome_stacked(metrics.welcome_width()));
        assert!(metrics.welcome_logo_width(false) < metrics.welcome_logo_width(true));
        assert!(metrics.welcome_logo_width(true) < metrics.welcome_width());
    }
}
