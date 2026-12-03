//! Paleta del grid de terminal.
//!
//! `axf_ui` no conoce el motor VT: aquí solo se exponen colores resueltos. El
//! render del terminal pide un color por índice ANSI y esta paleta decide. Se
//! construye desde la sección `[terminal]` del tema activo (ver
//! [`super::Theme::terminal`]).

use crate::gpui::{Hsla, rgb};

/// Niveles de cada canal del cubo 6×6×6 de xterm (índices 16–231).
const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Paleta que usa el grid de terminal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalPalette {
    /// Texto por defecto (`SGR 39`).
    pub foreground: Hsla,
    /// Fondo por defecto (`SGR 49`).
    pub background: Hsla,
    /// Color del cursor.
    pub cursor: Hsla,
    /// Fondo de selección.
    pub selection: Hsla,
    dim_foreground: Hsla,
    ansi: [Hsla; 16],
}

impl TerminalPalette {
    /// Construye una paleta completa desde un tema.
    pub fn new(
        foreground: Hsla,
        background: Hsla,
        cursor: Hsla,
        selection: Hsla,
        dim_foreground: Hsla,
        ansi: [Hsla; 16],
    ) -> Self {
        Self {
            foreground,
            background,
            cursor,
            selection,
            dim_foreground,
            ansi,
        }
    }

    /// Texto atenuado (`SGR 2`).
    pub fn dim_foreground(&self) -> Hsla {
        self.dim_foreground
    }

    /// Los 16 colores ANSI del tema.
    pub fn ansi16(&self) -> &[Hsla; 16] {
        &self.ansi
    }

    /// Paleta neutra para tests y diagnósticos sin tema activo.
    ///
    /// No se usa en runtime: la app siempre pasa la paleta del tema activo.
    #[doc(hidden)]
    pub fn placeholder() -> Self {
        let color = Hsla::default();
        Self {
            foreground: color,
            background: color,
            cursor: color,
            selection: color,
            dim_foreground: color,
            ansi: [color; 16],
        }
    }

    /// Resuelve un color indexado de 256 colores.
    pub fn ansi(&self, index: u8) -> Hsla {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                let value = usize::from(index) - 16;
                let r = CUBE_LEVELS[value / 36];
                let g = CUBE_LEVELS[(value % 36) / 6];
                let b = CUBE_LEVELS[value % 6];
                rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
            }
            232..=255 => {
                let level = 8 + 10 * (u32::from(index) - 232);
                rgb(level << 16 | level << 8 | level).into()
            }
        }
    }

    /// Resuelve un índice de `NamedColor` de alacritty (incluye fg/bg/cursor
    /// y las variantes atenuadas).
    pub fn named(&self, index: usize) -> Hsla {
        match index {
            0..=15 => self.ansi(index as u8),
            256 | 267 => self.foreground,
            257 => self.background,
            258 => self.cursor,
            259..=266 => self.ansi((index - 259) as u8),
            268 => self.dim_foreground,
            other => self.ansi(other as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    #[test]
    fn ansi_16_and_256_resolve() {
        let palette = Theme::fallback().terminal;
        assert_ne!(palette.ansi(1), palette.ansi(2));
        assert_eq!(palette.ansi(16), rgb(0).into());
        assert_eq!(palette.ansi(255), rgb(0xeeeeee).into());
        assert_eq!(palette.named(257), palette.background);
        assert_eq!(palette.named(258), palette.cursor);
        assert_eq!(palette.named(268), palette.dim_foreground());
    }
}
