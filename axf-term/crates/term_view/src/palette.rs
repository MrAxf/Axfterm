//! Proyección de la paleta del tema (`Hsla`) a la del motor (`Rgb` de 8 bits).
//!
//! El motor solo necesita bytes RGB para contestar `OSC 4/10/11/12`; la vista
//! pinta con la paleta GPUI del tema.

use axf_core::{AnsiPalette, Rgb};
use axf_ui::gpui::Hsla;
use axf_ui::theme::TerminalPalette;

/// Convierte la paleta del tema activo en la paleta ANSI del motor.
pub fn ansi_palette(palette: &TerminalPalette) -> AnsiPalette {
    AnsiPalette {
        foreground: to_rgb(palette.foreground),
        background: to_rgb(palette.background),
        cursor: to_rgb(palette.cursor),
        selection: to_rgb(palette.selection),
        dim_foreground: to_rgb(palette.dim_foreground()),
        ansi: palette.ansi16().map(to_rgb),
    }
}

fn to_rgb(color: Hsla) -> Rgb {
    let rgba = color.to_rgb();
    Rgb::new(channel(rgba.r), channel(rgba.g), channel(rgba.b))
}

fn channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_ui::gpui::rgb;

    #[test]
    fn converts_hsla_back_to_bytes() {
        let red: Hsla = rgb(0xff0000).into();
        let gray: Hsla = rgb(0x808080).into();
        assert_eq!(to_rgb(red), Rgb::new(255, 0, 0));
        assert_eq!(to_rgb(gray), Rgb::new(128, 128, 128));
    }

    #[test]
    fn maps_every_slot() {
        let mut ansi = [Hsla::default(); 16];
        ansi[1] = rgb(0x112233).into();
        let palette = TerminalPalette::new(
            rgb(0xffffff).into(),
            rgb(0x000000).into(),
            rgb(0x00ff00).into(),
            rgb(0x0000ff).into(),
            rgb(0x777777).into(),
            ansi,
        );
        let converted = ansi_palette(&palette);
        assert_eq!(converted.foreground, Rgb::new(255, 255, 255));
        assert_eq!(converted.background, Rgb::new(0, 0, 0));
        assert_eq!(converted.cursor, Rgb::new(0, 255, 0));
        assert_eq!(converted.selection, Rgb::new(0, 0, 255));
        assert_eq!(converted.dim_foreground, Rgb::new(0x77, 0x77, 0x77));
        assert_eq!(converted.ansi[1], Rgb::new(0x11, 0x22, 0x33));
    }
}
