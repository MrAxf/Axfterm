//! Paleta ANSI sin GPUI para responder a las consultas de color de la
//! aplicación (`OSC 4/10/11/12`).
//!
//! La vista construye una `AnsiPalette` a partir del tema activo; el motor solo
//! necesita bytes RGB para contestar al PTY.

/// Color RGB de 8 bits por canal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Rojo.
    pub r: u8,
    /// Verde.
    pub g: u8,
    /// Azul.
    pub b: u8,
}

impl Rgb {
    /// Construye un color a partir de sus canales.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Niveles de cada eje del cubo de color 6x6x6 de xterm.
const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Paleta de terminal: colores por defecto más las 16 entradas ANSI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnsiPalette {
    /// Texto por defecto (`SGR 39`).
    pub foreground: Rgb,
    /// Fondo por defecto (`SGR 49`).
    pub background: Rgb,
    /// Color del cursor.
    pub cursor: Rgb,
    /// Fondo de selección.
    pub selection: Rgb,
    /// Texto atenuado por defecto.
    pub dim_foreground: Rgb,
    /// Las 16 entradas ANSI (normales y brillantes).
    pub ansi: [Rgb; 16],
}

impl AnsiPalette {
    /// Paleta neutra (todo negro) para tests y para arrancar antes del tema.
    pub fn placeholder() -> Self {
        let color = Rgb::default();
        Self {
            foreground: color,
            background: color,
            cursor: color,
            selection: color,
            dim_foreground: color,
            ansi: [color; 16],
        }
    }

    /// Resuelve un color indexado de 256 colores: 16 ANSI, cubo 6x6x6 y rampa
    /// de grises.
    pub fn ansi(&self, index: u8) -> Rgb {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                let value = usize::from(index) - 16;
                Rgb::new(
                    CUBE_LEVELS[value / 36],
                    CUBE_LEVELS[(value % 36) / 6],
                    CUBE_LEVELS[value % 6],
                )
            }
            232..=255 => {
                let level = 8 + 10 * (index - 232);
                Rgb::new(level, level, level)
            }
        }
    }

    /// Resuelve un índice de `NamedColor` de alacritty (incluye fg/bg/cursor y
    /// las variantes atenuadas).
    pub fn named(&self, index: usize) -> Rgb {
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

    fn sample() -> AnsiPalette {
        let mut palette = AnsiPalette::placeholder();
        for (index, slot) in palette.ansi.iter_mut().enumerate() {
            *slot = Rgb::new(index as u8, 0, 0);
        }
        palette.foreground = Rgb::new(1, 2, 3);
        palette.background = Rgb::new(4, 5, 6);
        palette.cursor = Rgb::new(7, 8, 9);
        palette.dim_foreground = Rgb::new(10, 11, 12);
        palette
    }

    #[test]
    fn ansi_16_and_256_resolve() {
        let palette = sample();
        assert_ne!(palette.ansi(1), palette.ansi(2));
        assert_eq!(palette.ansi(16), Rgb::new(0, 0, 0));
        assert_eq!(palette.ansi(196), Rgb::new(255, 0, 0));
        assert_eq!(palette.ansi(231), Rgb::new(255, 255, 255));
        assert_eq!(palette.ansi(232), Rgb::new(8, 8, 8));
        assert_eq!(palette.ansi(255), Rgb::new(0xee, 0xee, 0xee));
    }

    #[test]
    fn named_colors_map_to_defaults() {
        let palette = sample();
        assert_eq!(palette.named(256), palette.foreground);
        assert_eq!(palette.named(267), palette.foreground);
        assert_eq!(palette.named(257), palette.background);
        assert_eq!(palette.named(258), palette.cursor);
        assert_eq!(palette.named(260), palette.ansi(1));
        assert_eq!(palette.named(268), palette.dim_foreground);
        assert_eq!(palette.named(3), palette.ansi(3));
    }
}
