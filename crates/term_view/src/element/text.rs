//! Colores de celda y runs de texto de una fila para el shaping.

use super::block_glyph::block_glyph;
use super::layout::Metrics;
use crate::debug::DebugRender;
use axf_core::{CellColor, SnapshotCell};
use axf_ui::gpui::{Hsla, StrikethroughStyle, TextRun, UnderlineStyle, px};
use axf_ui::theme::TerminalPalette;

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

        // Los elementos de bloque se pintan como quads (`block_glyph`); en el
        // texto ocupan su celda como un espacio.
        let ch = if cell.attrs.hidden || block_glyph(cell.ch).is_some() {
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
