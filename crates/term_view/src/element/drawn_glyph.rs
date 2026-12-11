//! Glifos que se dibujan con quads en vez de con la fuente: elementos de
//! bloque (`block_glyph`) y caracteres de caja (`box_glyph`).
//!
//! En el texto shapeado esas celdas van como espacio; aquí se pintan en su
//! color de primer plano.

use super::block_glyph::{BlockGlyph, block_glyph};
use super::box_glyph::{BoxGlyph, Cell, arc_shape, box_glyph, dashed_rects, line_rects};
use super::paint::GridPainter;
use super::text::resolve_cell_colors;
use axf_core::SnapshotCell;
use axf_ui::gpui::{Bounds, Hsla, PathBuilder, Window, fill, point, px, size};

/// Glifo dibujado a mano.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum DrawnGlyph {
    Block(BlockGlyph),
    Box(BoxGlyph),
}

/// Cómo dibujar `ch`, o `None` si sale de la fuente.
pub(super) fn drawn_glyph(ch: char) -> Option<DrawnGlyph> {
    block_glyph(ch)
        .map(DrawnGlyph::Block)
        .or_else(|| box_glyph(ch).map(DrawnGlyph::Box))
}

impl GridPainter<'_> {
    /// Glifos dibujados de una fila en su color de primer plano.
    pub(super) fn drawn_glyphs_row(&self, cells: &[SnapshotCell], row: usize, window: &mut Window) {
        for (column, cell) in cells.iter().enumerate().take(self.cols) {
            if cell.attrs.hidden || cell.attrs.wide_spacer {
                continue;
            }
            if let Some(glyph) = drawn_glyph(cell.ch) {
                let (foreground, _) = resolve_cell_colors(cell, &self.metrics.palette);
                self.drawn(glyph, column, row, foreground, window);
            }
        }
    }

    /// Pinta `glyph` en la celda `(column, row)`.
    pub(super) fn drawn(
        &self,
        glyph: DrawnGlyph,
        column: usize,
        row: usize,
        color: Hsla,
        window: &mut Window,
    ) {
        match glyph {
            DrawnGlyph::Block(glyph) => self.block(glyph, column, row, color, window),
            DrawnGlyph::Box(glyph) => self.box_lines(glyph, column, row, color, window),
        }
    }

    /// Pinta un carácter de caja; los bordes de la celda se calculan igual que
    /// en `block`, así dos celdas vecinas comparten el mismo valor.
    fn box_lines(
        &self,
        glyph: BoxGlyph,
        column: usize,
        row: usize,
        color: Hsla,
        window: &mut Window,
    ) {
        let (x, y) = (f32::from(self.origin.x), f32::from(self.origin.y));
        let width = f32::from(self.metrics.cell_width);
        let height = f32::from(self.metrics.line_height);
        let cell = Cell {
            left: x + width * column as f32,
            top: y + height * row as f32,
            right: x + width * (column as f32 + 1.0),
            bottom: y + height * (row as f32 + 1.0),
            scale: window.scale_factor().max(f32::EPSILON),
        };
        let mut paint = |[x0, y0, x1, y1]: [f32; 4]| {
            let bounds = Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0)));
            window.paint_quad(fill(bounds, color));
        };
        let arc = match glyph {
            BoxGlyph::Lines(arms) => {
                line_rects(arms, cell, &mut paint);
                None
            }
            BoxGlyph::Dashed {
                vertical,
                heavy,
                dashes,
            } => {
                dashed_rects(vertical, heavy, dashes, cell, &mut paint);
                None
            }
            BoxGlyph::Arc { down, right } => Some(arc_shape(down, right, cell, &mut paint)),
        };
        if let Some(arc) = arc
            && arc.radius > 0.0
        {
            let mut path = PathBuilder::stroke(px(arc.width));
            path.move_to(point(px(arc.start[0]), px(arc.start[1])));
            path.arc_to(
                point(px(arc.radius), px(arc.radius)),
                px(0.0),
                false,
                arc.sweep,
                point(px(arc.end[0]), px(arc.end[1])),
            );
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
}
