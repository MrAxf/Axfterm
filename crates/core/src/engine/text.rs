//! Texto plano de la pantalla activa y su historial.
//!
//! Solo lee el grid: a diferencia de la instantánea de cierre, no cambia de
//! pantalla (`swap_alt` borraría la de una TUI viva).

use alacritty_terminal::grid::{Dimensions, Grid, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};

use crate::graphics::PLACEHOLDER;

/// Últimas `lines` líneas con su historial, o la pantalla visible con `None`.
///
/// Une las filas partidas por ajuste de línea y quita las líneas en blanco
/// del final. En la pantalla alternativa no hay historial.
pub(super) fn grid_text(grid: &Grid<Cell>, lines: Option<usize>) -> String {
    let (top, limit) = match lines {
        Some(lines) => (grid.topmost_line().0, lines),
        None => (0, usize::MAX),
    };
    // De abajo arriba, para no recorrer un historial largo entero.
    let mut reversed: Vec<String> = Vec::new();
    for line in (top..grid.screen_lines() as i32).rev() {
        let row = &grid[Line(line)];
        let mut text = row_text(row, grid.columns());
        if wraps(row, grid.columns())
            && let Some(rest) = reversed.last_mut()
        {
            text.push_str(rest);
            *rest = text;
            continue;
        }
        text.truncate(text.trim_end().len());
        if text.is_empty() && reversed.is_empty() {
            continue;
        }
        if reversed.len() >= limit {
            break;
        }
        reversed.push(text);
    }
    reversed.reverse();
    reversed.join("\n")
}

fn wraps(row: &Row<Cell>, cols: usize) -> bool {
    cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE)
}

fn row_text(row: &Row<Cell>, cols: usize) -> String {
    let mut text = String::with_capacity(cols);
    for column in 0..cols {
        let cell = &row[Column(column)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        if cell.c == PLACEHOLDER || cell.c.is_control() {
            text.push(' ');
            continue;
        }
        text.push(cell.c);
        text.extend(cell.zerowidth().into_iter().flatten());
    }
    text
}

#[cfg(test)]
mod tests {
    use crate::EngineBench;

    #[test]
    fn joins_wrapped_rows_and_limits_history() {
        let mut engine = EngineBench::new(5, 3, 8, 16);
        engine.advance(b"uno\r\nabcdefgh\r\n\x1b[2mtenue\x1b[0m\r\nfin");
        assert_eq!(engine.text(Some(100)), "uno\nabcdefgh\ntenue\nfin");
        assert_eq!(engine.text(Some(2)), "tenue\nfin");
        assert_eq!(engine.text(Some(3)), "abcdefgh\ntenue\nfin");
        assert_eq!(engine.text(None), "fgh\ntenue\nfin");
        assert_eq!(engine.text(Some(0)), "");
    }

    #[test]
    fn reading_the_alternate_screen_keeps_it() {
        let mut engine = EngineBench::new(20, 4, 8, 16);
        engine.advance(b"shell\r\n\x1b[?1049h\x1b[HTUI viva");
        assert_eq!(engine.text(Some(50)), "TUI viva");
        assert_eq!(engine.text(None), "TUI viva");
        engine.advance(b"\x1b[?1049l");
        assert_eq!(engine.text(None), "shell");
    }
}
