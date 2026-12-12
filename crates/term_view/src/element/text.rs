//! Colores de celda y runs de texto de una fila para el shaping.

use super::drawn_glyph::drawn_glyph;
use super::layout::Metrics;
use crate::debug::DebugRender;
use axf_core::{CellColor, SnapshotCell};
use axf_ui::gpui::{Hsla, StrikethroughStyle, TextRun, UnderlineStyle, px};
use axf_ui::theme::TerminalPalette;
use std::ops::Range;

/// Búferes reutilizados con el texto de una fila listo para shapear.
pub(crate) struct RowText<'a> {
    pub(crate) text: &'a mut String,
    pub(crate) runs: &'a mut Vec<TextRun>,
    /// `(byte de inicio, columna)` de cada celda en `text`.
    pub(crate) columns: &'a mut Vec<(usize, usize)>,
}

/// Construye el texto, los runs y el mapa byte→columna de una fila.
pub(super) fn row_text_runs(
    cells: &[SnapshotCell],
    combining: &[(usize, char)],
    metrics: &Metrics,
    debug: DebugRender,
    out: RowText<'_>,
) {
    let RowText {
        text,
        runs,
        columns,
    } = out;
    text.clear();
    runs.clear();
    columns.clear();
    let mut current: Option<(RunKey, usize)> = None;
    let mut combining_index = 0;

    for (column, cell) in cells.iter().enumerate() {
        if cell.attrs.wide_spacer {
            continue;
        }

        // Bloques y cajas se pintan como quads (`drawn_glyph`); en el
        // texto ocupan su celda como un espacio.
        let ch = if cell.attrs.hidden || drawn_glyph(cell.ch).is_some() {
            ' '
        } else {
            cell.ch
        };
        let (foreground, _) = resolve_cell_colors(cell, &metrics.palette);
        let key = RunKey {
            color: foreground,
            bold: cell.attrs.bold,
            italic: cell.attrs.italic,
            underline: cell.attrs.underline && !debug.no_underline,
            strikethrough: cell.attrs.strikethrough && !debug.no_underline,
        };
        let mut len = ch.len_utf8();
        columns.push((text.len(), column));
        text.push(ch);

        while combining_index < combining.len() && combining[combining_index].0 < column {
            combining_index += 1;
        }
        while combining_index < combining.len() && combining[combining_index].0 == column {
            let extra = combining[combining_index].1;
            text.push(extra);
            len += extra.len_utf8();
            combining_index += 1;
        }

        match current {
            Some((previous, previous_len)) if previous == key => {
                current = Some((previous, previous_len + len));
            }
            Some((previous, previous_len)) => {
                runs.push(make_run(previous, previous_len, metrics));
                current = Some((key, len));
            }
            None => current = Some((key, len)),
        }
    }

    if let Some((key, len)) = current {
        runs.push(make_run(key, len, metrics));
    }
}

/// Bytes de la celda de `column` en el texto de la fila; `None` si no
/// tiene texto propio (mitad derecha de un ancho o fuera de la fila).
pub(super) fn cell_bytes(
    columns: &[(usize, usize)],
    column: usize,
    text_len: usize,
) -> Option<Range<usize>> {
    let index = columns.iter().position(|(_, cell)| *cell == column)?;
    let start = columns[index].0;
    let end = columns.get(index + 1).map_or(text_len, |(byte, _)| *byte);
    (end > start).then_some(start..end)
}

/// Runs recortados al rango de bytes `range` del texto de la fila, para
/// shapear un segmento por separado.
pub(super) fn slice_runs(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut sliced = Vec::new();
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let from = start.max(range.start);
        let to = end.min(range.end);
        if to > from {
            sliced.push(TextRun {
                len: to - from,
                ..run.clone()
            });
        }
        start = end;
    }
    sliced
}

/// Atributos que parten un run: dos celdas con la misma clave comparten run.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RunKey {
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
}

fn make_run(key: RunKey, len: usize, metrics: &Metrics) -> TextRun {
    let mut run_font = metrics.font.clone();
    if key.bold {
        run_font = run_font.bold();
    }
    if key.italic {
        run_font = run_font.italic();
    }

    TextRun {
        len,
        font: run_font,
        color: key.color,
        background_color: None,
        underline: key.underline.then_some(UnderlineStyle {
            thickness: px(1.0),
            color: Some(key.color),
            wavy: false,
        }),
        strikethrough: key.strikethrough.then_some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(key.color),
        }),
    }
}

/// Colores efectivos `(texto, fondo)` de una celda: inverso y atenuado.
pub(super) fn resolve_cell_colors(cell: &SnapshotCell, palette: &TerminalPalette) -> (Hsla, Hsla) {
    let mut foreground = resolve_color(cell.fg, true, palette);
    let background = resolve_color(cell.bg, false, palette);
    let background = if cell.attrs.reverse {
        std::mem::replace(&mut foreground, background)
    } else {
        background
    };

    if cell.attrs.dim {
        foreground = if matches!(cell.fg, CellColor::Default) {
            palette.dim_foreground()
        } else {
            foreground.opacity(0.75)
        };
    }

    (foreground, background)
}

fn resolve_color(color: CellColor, foreground: bool, palette: &TerminalPalette) -> Hsla {
    match color {
        CellColor::Default => {
            if foreground {
                palette.foreground
            } else {
                palette.background
            }
        }
        CellColor::Indexed(index) => palette.ansi(index),
        CellColor::Rgb(rgb) => axf_ui::gpui::rgb(rgb).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_ui::gpui::{font, rgb};

    fn run(len: usize, color: u32) -> TextRun {
        TextRun {
            len,
            font: font("Test"),
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    #[test]
    fn slices_runs_to_a_byte_range() {
        let runs = [run(3, 0xff0000), run(2, 0x00ff00), run(4, 0x0000ff)];
        let lens = |range: Range<usize>| -> Vec<(usize, Hsla)> {
            slice_runs(&runs, range)
                .iter()
                .map(|run| (run.len, run.color))
                .collect()
        };
        assert_eq!(lens(0..3), vec![(3, runs[0].color)]);
        assert_eq!(lens(2..4), vec![(1, runs[0].color), (1, runs[1].color)]);
        assert_eq!(lens(4..9), vec![(1, runs[1].color), (4, runs[2].color)]);
        assert!(lens(9..9).is_empty());
    }

    #[test]
    fn finds_the_bytes_of_a_cell() {
        // "a漢é" con `é` = e + U+0301: el ancho ocupa las columnas 1–2.
        let columns = [(0, 0), (1, 1), (4, 3)];
        assert_eq!(cell_bytes(&columns, 0, 7), Some(0..1));
        assert_eq!(cell_bytes(&columns, 1, 7), Some(1..4));
        assert_eq!(cell_bytes(&columns, 2, 7), None);
        assert_eq!(cell_bytes(&columns, 3, 7), Some(4..7));
        assert_eq!(cell_bytes(&columns, 9, 7), None);
    }
}
