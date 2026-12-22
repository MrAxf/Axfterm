//! Pintado fuera del texto: fondos por runs, selección, enlaces, cursor y
//! scrollbar. Todo en quads; el texto lo pinta `GridRow`.

use super::layout::Metrics;
use super::text::resolve_cell_colors;
use super::{CursorPaint, ScrollbarPaint};
use crate::debug::DebugRender;
use crate::links::CellSpan;
use crate::scrollbar::ScrollbarGeometry;
use axf_core::{
    CellColor, CursorShape, CursorSnapshot, HyperlinkSpan, SelectionSpan, SnapshotCell,
};
use axf_ui::gpui::{
    BorderStyle, Bounds, Hsla, Pixels, Point, Window, fill, outline, point, px, quad, size,
    transparent_black,
};

/// Geometría del grid visible durante un `paint`.
pub(super) struct GridPainter<'a> {
    pub(super) origin: Point<Pixels>,
    pub(super) cols: usize,
    pub(super) metrics: &'a Metrics,
}

impl GridPainter<'_> {
    fn cell_width(&self) -> Pixels {
        self.metrics.cell_width
    }

    fn line_height(&self) -> Pixels {
        self.metrics.line_height
    }

    /// Fondos de una fila agrupados en runs del mismo color; las celdas con
    /// fondo por defecto no se pintan (ya lo hace el fondo del grid).
    pub(super) fn row_background(
        &self,
        cells: &[SnapshotCell],
        row: usize,
        debug: DebugRender,
        window: &mut Window,
    ) {
        if debug.no_bg {
            return;
        }

        let cols = self.cols;
        let overlap = if debug.bg_overlap { px(1.0) } else { px(0.0) };
        let mut run: Option<(usize, usize, Hsla)> = None;

        for (column, cell) in cells.iter().enumerate().take(cols.min(cells.len())) {
            let cell = *cell;
            if cell.attrs.wide_spacer {
                continue;
            }
            let width = if cell.attrs.wide { 2 } else { 1 };
            let (_, background) = resolve_cell_colors(&cell, &self.metrics.palette);
            let paint = cell.attrs.reverse || cell.bg != CellColor::Default;

            if !paint {
                if let Some((start, end, color)) = run.take() {
                    self.background_quad(start, end, row, overlap, color, window);
                }
                continue;
            }

            match run {
                Some((start, end, color)) if color == background && end == column => {
                    run = Some((start, (column + width).min(cols), color));
                }
                Some((start, end, color)) => {
                    self.background_quad(start, end, row, overlap, color, window);
                    run = Some((column, (column + width).min(cols), background));
                }
                None => run = Some((column, (column + width).min(cols), background)),
            }
        }

        if let Some((start, end, color)) = run {
            self.background_quad(start, end, row, overlap, color, window);
        }
    }

    fn background_quad(
        &self,
        start: usize,
        end: usize,
        row: usize,
        overlap: Pixels,
        color: Hsla,
        window: &mut Window,
    ) {
        if end <= start {
            return;
        }
        let x = self.origin.x + self.cell_width() * start;
        let y = self.origin.y + self.line_height() * row;
        window.paint_quad(fill(
            Bounds::new(
                point(x, y),
                size(
                    self.cell_width() * (end - start),
                    self.line_height() + overlap,
                ),
            ),
            color,
        ));
    }

    /// Tramo de la selección que cae en `row`.
    pub(super) fn selection_row(&self, selection: SelectionSpan, row: usize, window: &mut Window) {
        let cols = self.cols;
        if row < selection.start_line || row > selection.end_line || cols == 0 {
            return;
        }

        let (start, end) = if selection.block || selection.start_line == selection.end_line {
            (selection.start_col, selection.end_col)
        } else if row == selection.start_line {
            (selection.start_col, cols - 1)
        } else if row == selection.end_line {
            (0, selection.end_col)
        } else {
            (0, cols - 1)
        };
        if end < start {
            return;
        }

        let x = self.origin.x + self.cell_width() * start;
        let y = self.origin.y + self.line_height() * row;
        window.paint_quad(fill(
            Bounds::new(
                point(x, y),
                size(self.cell_width() * (end - start + 1), self.line_height()),
            ),
            self.metrics.palette.selection.opacity(0.45),
        ));
    }

    /// Subrayado de un hipervínculo `OSC 8`.
    pub(super) fn hyperlink(&self, link: &HyperlinkSpan, row: usize, window: &mut Window) {
        let start = link.start.min(self.cols);
        let end = link.end.min(self.cols);
        if end <= start {
            return;
        }
        let x = self.origin.x + self.cell_width() * start;
        let y = self.origin.y + self.line_height() * (row + 1) - px(1.0);
        window.paint_quad(fill(
            Bounds::new(
                point(x, y),
                size(self.cell_width() * (end - start), px(1.0)),
            ),
            self.metrics.palette.ansi(12).opacity(0.85),
        ));
    }

    /// Subrayado del enlace resaltado (`Ctrl` sobre una URL o ruta).
    pub(super) fn link_hover(&self, span: CellSpan, window: &mut Window) {
        let start = span.start.min(self.cols);
        let end = span.end.min(self.cols);
        if end <= start {
            return;
        }
        let thickness = (self.line_height() * 0.08).max(px(1.0)).round();
        let x = self.origin.x + self.cell_width() * start;
        let y = self.origin.y + self.line_height() * (span.row + 1) - thickness;
        window.paint_quad(fill(
            Bounds::new(
                point(x, y),
                size(self.cell_width() * (end - start), thickness),
            ),
            self.metrics.palette.cursor,
        ));
    }

    /// Cursor según su forma (`DECSCUSR`), el foco y el parpadeo.
    ///
    /// Con foco: bloque, barra y subrayado opacos (el glifo del bloque se
    /// repinta encima en el color del fondo). Sin foco: contorno hueco, sin
    /// parpadeo. En la fase apagada del parpadeo no se pinta nada.
    pub(super) fn cursor(
        &self,
        cursor: CursorSnapshot,
        paint: CursorPaint,
        wide: bool,
        window: &mut Window,
    ) {
        if paint.focused && !paint.visible {
            return;
        }
        let cell_width = self.cell_width() * if wide { 2.0 } else { 1.0 };
        let line_height = self.line_height();
        let x = self.origin.x + self.cell_width() * cursor.column;
        let y = self.origin.y + line_height * cursor.line;
        let color = self.metrics.palette.cursor;
        let stroke = (self.cell_width() * 0.12).max(px(1.5));
        let cell = Bounds::new(point(x, y), size(cell_width, line_height));
        let alpha = if paint.focused { 1.0 } else { 0.5 };

        match cursor.shape {
            CursorShape::Beam => {
                let bounds = Bounds::new(point(x, y), size(stroke, line_height));
                window.paint_quad(fill(bounds, color.opacity(alpha)));
            }
            CursorShape::Underline => {
                let bounds =
                    Bounds::new(point(x, y + line_height - stroke), size(cell_width, stroke));
                window.paint_quad(fill(bounds, color.opacity(alpha)));
            }
            CursorShape::Block | CursorShape::Default if paint.focused => {
                window.paint_quad(fill(cell, color))
            }
            CursorShape::Block | CursorShape::Default | CursorShape::HollowBlock => {
                window.paint_quad(outline(cell, color.opacity(0.8), BorderStyle::Solid));
            }
        }
    }

    /// Líneas entre filas (`AXFTERM_DEBUG_ROW_LINES`).
    pub(super) fn row_lines(&self, rows: usize, window: &mut Window) {
        let color = self.metrics.palette.cursor.opacity(0.5);
        for row in 0..=rows {
            let y = self.origin.y + self.line_height() * row;
            window.paint_quad(fill(
                Bounds::new(
                    point(self.origin.x, y),
                    size(self.cell_width() * self.cols, px(1.0)),
                ),
                color,
            ));
        }
    }
}

/// Scrollbar overlay del historial, centrada en el carril derecho (el
/// padding de la vista) para no tapar texto.
/// Borde izquierdo de la scrollbar: centrada en el padding y, si no cabe,
/// pegada al borde interior.
pub(super) fn scrollbar_x(bounds: Bounds<Pixels>, paint: ScrollbarPaint) -> Pixels {
    if paint.lane >= paint.width {
        bounds.right() + (paint.lane - paint.width) / 2.0
    } else {
        bounds.right() - paint.width
    }
}

pub(super) fn paint_scrollbar(
    bounds: Bounds<Pixels>,
    rows: usize,
    display_offset: usize,
    history_size: usize,
    paint: ScrollbarPaint,
    metrics: &Metrics,
    window: &mut Window,
) {
    let line_height = f32::from(metrics.line_height);
    let Some(geometry) = ScrollbarGeometry::new(
        line_height * rows as f32,
        rows,
        history_size,
        display_offset,
        line_height,
    ) else {
        return;
    };

    let width = paint.width;
    let x = scrollbar_x(bounds, paint);
    let y = bounds.origin.y;
    let radius = width / 2.0;
    let foreground = metrics.palette.foreground;
    if paint.emphasized {
        window.paint_quad(quad(
            Bounds::new(point(x, y), size(width, px(geometry.track_height))),
            radius,
            foreground.opacity(0.06 * paint.opacity),
            px(0.0),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
    let alpha = if paint.emphasized { 0.5 } else { 0.32 };
    window.paint_quad(quad(
        Bounds::new(
            point(x, y + px(geometry.thumb_top)),
            size(width, px(geometry.thumb_height)),
        ),
        radius,
        foreground.opacity(alpha * paint.opacity),
        px(0.0),
        transparent_black(),
        BorderStyle::default(),
    ));
}
