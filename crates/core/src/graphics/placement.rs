//! Anclaje de imágenes al grid con celdas de relleno.
//!
//! Cada celda que cubre la imagen se convierte en un espacio sin colores que
//! lleva el hipervínculo interno `axf-img:<id>/<fila>/<col0>/<ancho>x<alto>`.
//! Las filas se recorren con `linefeed`, así que una imagen más alta que el
//! hueco restante desplaza la pantalla igual que lo haría el texto.

use super::{CellPixels, ImageId, ImageSpan};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Hyperlink};
use alacritty_terminal::vte::ansi::Handler;

/// Prefijo de las URIs internas de imagen.
pub(crate) const URI_PREFIX: &str = "axf-img:";

/// Tope de filas de celdas de una imagen.
const MAX_ROWS: usize = 1_000;

/// Dónde queda el cursor tras colocar la imagen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorAfter {
    /// kitty: tras la última celda de la última fila.
    KittyEnd,
    /// kitty con `C=1`: donde estaba.
    Stay,
    /// Sixel (xterm, Windows Terminal): última fila de la imagen, columna
    /// inicial.
    SixelBottom,
}

/// Imagen lista para anclar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) id: ImageId,
    /// Celdas que ocupa.
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    /// Tamaño mostrado en píxeles de dispositivo.
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) cursor: CursorAfter,
}

impl Placement {
    /// Imagen mostrada a `width`×`height` píxeles de dispositivo. A tamaño
    /// natural es el tamaño de la imagen: un píxel por píxel de dispositivo.
    pub(crate) fn sized(
        id: ImageId,
        width: u32,
        height: u32,
        cell: CellPixels,
        cursor: CursorAfter,
    ) -> Self {
        Self {
            id,
            cols: cells_for(width, cell.width),
            rows: cells_for(height, cell.height),
            width,
            height,
            cursor,
        }
    }
}

/// Celdas necesarias para `pixels` (al menos una).
pub(crate) fn cells_for(pixels: u32, cell: u32) -> usize {
    (pixels.div_ceil(cell.max(1)).max(1)) as usize
}

/// Escribe las celdas de relleno desde el cursor y lo deja según `cursor`.
pub(crate) fn place<L: EventListener>(term: &mut Term<L>, placement: &Placement) {
    let columns = term.columns();
    let start = term.grid().cursor.point;
    let col0 = if term.grid().cursor.input_needs_wrap {
        // Tras escribir en la última columna el cursor "está" en la siguiente
        // línea; se respeta para no pisar el último carácter.
        term.carriage_return();
        term.linefeed();
        0
    } else {
        start.column.0
    };
    let start_line = term.grid().cursor.point.line.0;
    let width = placement.cols.min(columns.saturating_sub(col0));
    let rows = placement.rows.min(MAX_ROWS);

    for row in 0..rows {
        if row > 0 {
            term.linefeed();
        }
        let line = term.grid().cursor.point.line;
        let link = Hyperlink::new(
            None::<String>,
            format!(
                "{URI_PREFIX}{}/{row}/{col0}/{}x{}",
                placement.id, placement.width, placement.height
            ),
        );
        let grid_row = &mut term.grid_mut()[line];
        for column in col0..col0 + width {
            let cell = &mut grid_row[Column(column)];
            *cell = Cell::default();
            cell.set_hyperlink(Some(link.clone()));
        }
    }

    let end_line = term.grid().cursor.point.line.0;
    let cursor = &mut term.grid_mut().cursor;
    cursor.input_needs_wrap = false;
    match placement.cursor {
        CursorAfter::KittyEnd => {
            let column = col0 + width;
            if column >= columns {
                cursor.point.column = Column(columns.saturating_sub(1));
                cursor.input_needs_wrap = true;
            } else {
                cursor.point.column = Column(column);
            }
        }
        CursorAfter::SixelBottom => cursor.point.column = Column(col0),
        CursorAfter::Stay => {
            // Lo que se desplazó la pantalla al bajar filas.
            let advanced = rows.saturating_sub(1) as i32;
            let scrolled = (start_line + advanced - end_line).max(0);
            cursor.point.line = Line((start.line.0 - scrolled).max(0));
            cursor.point.column = start.column;
        }
    }
}

/// Lee una URI de imagen: `(id, fila, col0, ancho, alto)`.
pub(crate) fn parse_uri(uri: &str) -> Option<(ImageId, usize, usize, u32, u32)> {
    let rest = uri.strip_prefix(URI_PREFIX)?;
    let mut parts = rest.split('/');
    let id = parts.next()?.parse().ok()?;
    let row = parts.next()?.parse().ok()?;
    let col0 = parts.next()?.parse().ok()?;
    let (width, height) = parts.next()?.split_once('x')?;
    Some((id, row, col0, width.parse().ok()?, height.parse().ok()?))
}

/// Id de imagen de una URI interna, sin validar el resto.
pub(crate) fn uri_image(uri: &str) -> Option<ImageId> {
    uri.strip_prefix(URI_PREFIX)?
        .split('/')
        .next()?
        .parse()
        .ok()
}

/// Tramos de imagen de una fila del grid.
pub(crate) fn row_spans(row: &alacritty_terminal::grid::Row<Cell>, cols: usize) -> Vec<ImageSpan> {
    let mut spans: Vec<ImageSpan> = Vec::new();
    for column in 0..cols {
        let Some(link) = row[Column(column)].hyperlink() else {
            continue;
        };
        let Some((id, tile_row, col0, width, height)) = parse_uri(link.uri()) else {
            continue;
        };
        let span = ImageSpan {
            start: column,
            end: column + 1,
            id,
            tile_row,
            col0,
            width,
            height,
        };
        match spans.last_mut() {
            Some(last) if last.end == column && same_tile_row(last, &span) => last.end += 1,
            _ => spans.push(span),
        }
    }
    spans
}

/// Dos tramos pertenecen a la misma fila de la misma colocación.
pub(crate) fn same_tile_row(a: &ImageSpan, b: &ImageSpan) -> bool {
    (a.id, a.tile_row, a.col0, a.width, a.height) == (b.id, b.tile_row, b.col0, b.width, b.height)
}

/// Borra las celdas de relleno de las filas `lines` que cumplan `matches`.
///
/// Devuelve si cambió alguna celda.
pub(crate) fn clear_cells<L: EventListener>(
    term: &mut Term<L>,
    lines: std::ops::Range<i32>,
    mut matches: impl FnMut(ImageId, usize) -> bool,
) -> bool {
    let columns = term.columns();
    let mut changed = false;
    for line in lines {
        let row = &mut term.grid_mut()[Line(line)];
        for column in 0..columns {
            let cell = &mut row[Column(column)];
            let Some(id) = cell.hyperlink().and_then(|link| uri_image(link.uri())) else {
                continue;
            };
            if matches(id, column) {
                *cell = Cell::default();
                changed = true;
            }
        }
    }
    changed
}

/// Ids de imagen en las filas `lines` cuya columna cumple `matches`.
pub(crate) fn find_images<L>(
    term: &Term<L>,
    lines: std::ops::Range<i32>,
    mut matches: impl FnMut(usize) -> bool,
) -> std::collections::HashSet<ImageId> {
    let mut ids = std::collections::HashSet::new();
    let columns = term.columns();
    let grid = term.grid();
    for line in lines {
        let row = &grid[Line(line)];
        for column in 0..columns {
            if !matches(column) {
                continue;
            }
            if let Some(id) = row[Column(column)]
                .hyperlink()
                .and_then(|link| uri_image(link.uri()))
            {
                ids.insert(id);
            }
        }
    }
    ids
}

/// Rango de líneas del grid activo, con historial.
pub(crate) fn all_lines<L>(term: &Term<L>) -> std::ops::Range<i32> {
    let history = term.grid().history_size() as i32;
    -history..term.screen_lines() as i32
}

/// Rango de líneas visibles en pantalla (sin historial).
pub(crate) fn screen_lines<L>(term: &Term<L>) -> std::ops::Range<i32> {
    0..term.screen_lines() as i32
}
