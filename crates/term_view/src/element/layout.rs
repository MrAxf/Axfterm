//! Métricas de celda: fuente resuelta, ancho de celda y altura de línea.

use crate::options::{SearchColors, TerminalStyle, ligatures_enabled};
use axf_ui::gpui::{
    Font, FontFallbacks, FontId, Pixels, Point, TextRun, TextSystem, Window, font, px,
    underline_y_offset,
};
use axf_ui::theme::TerminalPalette;

/// Fuente y tamaño de celda derivados del estilo.
#[derive(Clone, Debug)]
pub(crate) struct Metrics {
    pub(crate) font: Font,
    pub(crate) font_size: Pixels,
    /// La fuente puede formar ligaduras: hay que aislar la celda del cursor.
    pub(crate) ligatures: bool,
    pub(crate) cell_width: Pixels,
    pub(crate) line_height: Pixels,
    /// Baseline desde el borde superior de la fila, de la fuente primaria:
    /// fija para que un glifo de fallback no mueva la fila.
    pub(crate) baseline: Pixels,
    /// Subrayado y tachado desde el borde superior de la fila.
    pub(crate) underline_y: Pixels,
    pub(crate) strikethrough_y: Pixels,
    pub(crate) palette: TerminalPalette,
    /// Velos de la búsqueda.
    pub(crate) search: SearchColors,
}

/// Posición del grid en la ventana, para traducir el ratón a celdas.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GridGeometry {
    pub(crate) origin: Point<Pixels>,
    pub(crate) cell_width: Pixels,
    pub(crate) line_height: Pixels,
}

impl Metrics {
    pub(crate) fn new(window: &mut Window, style: &TerminalStyle) -> Self {
        let text_system = window.text_system();
        let mut font = font(&style.font_family);
        if !style.fallbacks.is_empty() {
            font.fallbacks = Some(FontFallbacks::from_fonts(
                style
                    .fallbacks
                    .iter()
                    .map(|family| family.to_string())
                    .collect(),
            ));
        }
        let mut font_id = text_system.resolve_font(&font);
        let mut cell_width = text_system
            .advance(font_id, style.font_size, 'M')
            .map(|advance| advance.width)
            .unwrap_or_else(|_| style.font_size * 0.6);

        // La terminal exige una familia monoespaciada. Si el tema entrega una
        // proporcional (o una que no resuelve), se cae a una instalada.
        if !is_monospaced(text_system, font_id, style.font_size) {
            let installed = text_system.all_font_names();
            for candidate in ["Cascadia Mono", "Consolas", "Courier New"] {
                if !installed.iter().any(|name| name == candidate) {
                    continue;
                }
                let candidate_font = axf_ui::gpui::font(candidate);
                let candidate_id = text_system.resolve_font(&candidate_font);
                if !is_monospaced(text_system, candidate_id, style.font_size) {
                    continue;
                }
                if let Ok(advance) = text_system.advance(candidate_id, style.font_size, 'M') {
                    font = candidate_font;
                    cell_width = advance.width;
                    break;
                }
            }
        }

        // Las features se fijan tras elegir la familia: el respaldo
        // monoespaciado de arriba crea un `Font` nuevo.
        font.features = style.font_features.clone();
        font_id = text_system.resolve_font(&font);

        // La altura natural (ascent + descent) es la que hace que los glifos de
        // bloque y las cajas de una TUI queden contiguos. Multiplicar el tamaño
        // de fuente dejaba una línea de 1 px entre filas.
        let ascent = text_system.ascent(font_id, style.font_size);
        let descent = text_system.descent(font_id, style.font_size);
        // GPUI entrega el descent con signo negativo en Windows. Restarlo da
        // exactamente la altura del glifo de bloque (█), así que las cajas y el
        // logo de una TUI quedan contiguos sin recortar el texto.
        let natural = if descent < px(0.0) {
            ascent - descent
        } else {
            ascent + descent
        };
        let natural = if natural > px(1.0) {
            natural
        } else {
            style.font_size * 1.2
        };
        let line_height = style
            .line_height
            .filter(|height| *height > px(0.0))
            .map(|height| height.max(natural))
            .unwrap_or(natural);

        if let Some(path) = std::env::var_os("AXFTERM_TRACE_FONT")
            && let Ok(mut file) = std::fs::File::create(path)
        {
            use std::io::Write as _;
            let block = text_system
                .typographic_bounds(font_id, style.font_size, '█')
                .map(|bounds| bounds.size);
            let _ = writeln!(
                file,
                "family={:?} size={:?} ascent={:?} descent={:?} line={:?} block={:?} cell={:?}",
                style.font_family, style.font_size, ascent, descent, line_height, block, cell_width
            );
        }

        // Las métricas de línea de DirectWrite pueden diferir de las de la
        // fuente; se miden con una línea de muestra para que el texto normal
        // quede exactamente donde lo dejaba `ShapedLine::paint`.
        let sample = text_system.layout_line(
            "M",
            style.font_size,
            &[TextRun {
                len: 1,
                font: font.clone(),
                color: style.palette.foreground,
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        let (line_ascent, line_descent) = if sample.ascent > px(0.0) {
            (sample.ascent, sample.descent)
        } else {
            (ascent, descent.abs())
        };
        let vertical = VerticalMetrics::new(line_height, line_ascent, line_descent);

        Self {
            font,
            font_size: style.font_size,
            ligatures: ligatures_enabled(&style.font_features),
            cell_width,
            line_height,
            baseline: vertical.baseline,
            underline_y: vertical.underline_y,
            strikethrough_y: vertical.strikethrough_y,
            palette: style.palette,
            search: style.search,
        }
    }

    /// Columnas y filas completas que caben en un hueco del tamaño dado.
    pub(crate) fn grid_for(&self, width: Pixels, height: Pixels) -> (usize, usize) {
        let cols = (f32::from(width) / f32::from(self.cell_width))
            .floor()
            .max(1.0) as usize;
        let rows = (f32::from(height) / f32::from(self.line_height))
            .floor()
            .max(1.0) as usize;
        (cols, rows)
    }
}

/// Posiciones verticales dentro de una fila; mismas fórmulas que
/// `ShapedLine::paint` de GPUI.
struct VerticalMetrics {
    baseline: Pixels,
    underline_y: Pixels,
    strikethrough_y: Pixels,
}

impl VerticalMetrics {
    fn new(line_height: Pixels, ascent: Pixels, descent: Pixels) -> Self {
        let padding_top = (line_height - ascent - descent) / 2.0;
        let baseline = padding_top + ascent;
        Self {
            baseline,
            underline_y: underline_y_offset(line_height, ascent, descent),
            strikethrough_y: (ascent * 0.5 + baseline) * 0.5,
        }
    }
}

fn is_monospaced(text_system: &TextSystem, font_id: FontId, font_size: Pixels) -> bool {
    let wide = text_system
        .advance(font_id, font_size, 'M')
        .map(|size| size.width);
    let narrow = text_system
        .advance(font_id, font_size, 'i')
        .map(|size| size.width);
    match (wide, narrow) {
        (Ok(wide), Ok(narrow)) => (f32::from(wide) - f32::from(narrow)).abs() < 0.5,
        _ => false,
    }
}

impl Metrics {
    /// Celda en píxeles de dispositivo `(ancho, alto)` para el PTY y el motor.
    ///
    /// Las aplicaciones dimensionan Sixel y kitty con este tamaño; en píxeles
    /// de dispositivo las imágenes se ven nítidas en pantallas HiDPI.
    pub(crate) fn device_cell(&self, scale_factor: f32) -> (u16, u16) {
        let scale = scale_factor.max(f32::EPSILON);
        (
            pixels_to_u16(self.cell_width * scale),
            pixels_to_u16(self.line_height * scale),
        )
    }
}

/// Píxeles lógicos a `u16` para el PTY (mínimo 1, saturado).
pub(crate) fn pixels_to_u16(pixels: Pixels) -> u16 {
    let value = f32::from(pixels).round();
    if value < 1.0 {
        1
    } else if value > f32::from(u16::MAX) {
        u16::MAX
    } else {
        value as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_saturate_to_u16() {
        assert_eq!(pixels_to_u16(px(0.2)), 1);
        assert_eq!(pixels_to_u16(px(16.4)), 16);
        assert_eq!(pixels_to_u16(px(1.0e6)), u16::MAX);
    }

    #[test]
    fn baseline_centers_the_primary_font_in_the_row() {
        let vertical = VerticalMetrics::new(px(20.0), px(12.0), px(4.0));
        assert_eq!(vertical.baseline, px(14.0));
        assert!(vertical.underline_y > vertical.baseline);
        assert!(vertical.strikethrough_y < vertical.baseline);
    }
}
