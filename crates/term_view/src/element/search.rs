//! Resaltado de la búsqueda (M15): velos sobre las coincidencias visibles,
//! contorno en la enfocada y marcas de posición en la scrollbar.

use super::ScrollbarPaint;
use super::layout::Metrics;
use super::paint::{GridPainter, scrollbar_x};
use axf_core::{MatchSpan, SearchStatus};
use axf_ui::gpui::{BorderStyle, Bounds, Pixels, Window, fill, point, px, quad, size};

/// Alto mínimo de una marca de la scrollbar.
const MARKER_HEIGHT: f32 = 2.0;

/// Columnas `[inicio, fin]` (inclusivas) de `span` en `row`; `None` si la
/// coincidencia no toca esa fila.
pub(super) fn span_columns(span: &MatchSpan, row: usize, cols: usize) -> Option<(usize, usize)> {
    if cols == 0 || row < span.start_line || row > span.end_line {
        return None;
    }
    let start = if row == span.start_line {
        span.start_col
    } else {
        0
    };
    let end = if row == span.end_line {
        span.end_col
    } else {
        cols - 1
    }
    .min(cols - 1);
    (start <= end).then_some((start, end))
}

impl GridPainter<'_> {
    /// Velo de cada coincidencia y, encima, la enfocada con contorno.
    pub(super) fn search_matches(
        &self,
        matches: &[MatchSpan],
        active: Option<MatchSpan>,
        rows: usize,
        window: &mut Window,
    ) {
        let colors = self.metrics.search;
        for span in matches.iter().filter(|span| Some(**span) != active) {
            for bounds in self.span_rects(span, rows) {
                window.paint_quad(fill(bounds, colors.matched));
            }
        }
        let Some(span) = active else {
            return;
        };
        let mut border = colors.active;
        border.a = 1.0;
        let stroke = (self.metrics.cell_width * 0.08).max(px(1.0)).round();
        for bounds in self.span_rects(&span, rows) {
            window.paint_quad(quad(
                bounds,
                px(2.0),
                colors.active,
                stroke,
                border,
                BorderStyle::default(),
            ));
        }
    }

    /// Rectángulos de `span` fila a fila.
    fn span_rects(&self, span: &MatchSpan, rows: usize) -> Vec<Bounds<Pixels>> {
        let cell_width = self.metrics.cell_width;
        let line_height = self.metrics.line_height;
        (span.start_line..=span.end_line)
            .filter(|row| *row < rows)
            .filter_map(|row| {
                let (start, end) = span_columns(span, row, self.cols)?;
                let origin = point(
                    self.origin.x + cell_width * start,
                    self.origin.y + line_height * row,
                );
                Some(Bounds::new(
                    origin,
                    size(cell_width * (end - start + 1), line_height),
                ))
            })
            .collect()
    }
}

/// Marcas de las coincidencias en el carril de la scrollbar.
pub(super) fn paint_search_markers(
    bounds: Bounds<Pixels>,
    rows: usize,
    status: &SearchStatus,
    scrollbar: ScrollbarPaint,
    metrics: &Metrics,
    window: &mut Window,
) {
    let track = metrics.line_height * rows as f32;
    if track <= px(0.0) {
        return;
    }
    let x = scrollbar_x(bounds, scrollbar);
    let mut color = metrics.search.active;
    color.a = 0.9;
    let height = px(MARKER_HEIGHT);
    for position in status.marker_positions() {
        let y = bounds.origin.y + (track - height) * position;
        window.paint_quad(fill(
            Bounds::new(point(x, y), size(scrollbar.width, height)),
            color,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::span_columns;
    use axf_core::MatchSpan;

    fn span(start: (usize, usize), end: (usize, usize)) -> MatchSpan {
        MatchSpan {
            start_line: start.0,
            start_col: start.1,
            end_line: end.0,
            end_col: end.1,
        }
    }

    #[test]
    fn una_fila() {
        let one = span((2, 3), (2, 7));
        assert_eq!(span_columns(&one, 2, 10), Some((3, 7)));
        assert_eq!(span_columns(&one, 1, 10), None);
        assert_eq!(span_columns(&one, 3, 10), None);
    }

    #[test]
    fn partida_por_ajuste() {
        let wrapped = span((0, 7), (2, 2));
        assert_eq!(span_columns(&wrapped, 0, 10), Some((7, 9)));
        assert_eq!(span_columns(&wrapped, 1, 10), Some((0, 9)));
        assert_eq!(span_columns(&wrapped, 2, 10), Some((0, 2)));
    }

    #[test]
    fn recorta_al_ancho() {
        let wide = span((0, 4), (0, 40));
        assert_eq!(span_columns(&wide, 0, 10), Some((4, 9)));
        assert_eq!(span_columns(&wide, 0, 0), None);
    }
}
