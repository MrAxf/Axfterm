//! Línea lógica: filas visibles unidas por ajuste de línea.
//!
//! Una URL o ruta larga que la terminal partió en varias filas se busca en el
//! texto unido y se vuelve a repartir en tramos de celdas por fila.

use crate::render_state::RenderState;

/// Tramo de celdas de una fila del viewport (`end` exclusivo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellSpan {
    pub(crate) row: usize,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// Texto de una línea lógica y, por carácter, la celda que ocupa.
#[derive(Clone, Debug, Default)]
pub(crate) struct LogicalLine {
    pub(crate) text: String,
    /// `(fila, columna, ancho)` de cada carácter de `text`.
    cells: Vec<(usize, usize, usize)>,
    /// Última fila de la línea (la siguiente línea lógica empieza después).
    pub(crate) last_row: usize,
}

impl LogicalLine {
    /// Línea lógica que contiene la fila `row` del viewport.
    pub(crate) fn build(state: &RenderState, row: usize) -> Self {
        let rows = state.cells.len();
        if row >= rows {
            return Self::default();
        }
        let wrapped = |row: usize| state.wrapped.get(row).copied().unwrap_or(false);
        let mut first_row = row;
        while first_row > 0 && wrapped(first_row - 1) {
            first_row -= 1;
        }
        let mut last_row = row;
        while last_row + 1 < rows && wrapped(last_row) {
            last_row += 1;
        }

        let mut line = Self {
            last_row,
            ..Self::default()
        };
        for row in first_row..=last_row {
            let cells = &state.cells[row];
            let combining = state.combining.get(row).map(Vec::as_slice).unwrap_or(&[]);
            for (column, cell) in cells.iter().enumerate() {
                if cell.attrs.wide_spacer {
                    continue;
                }
                let width = if cell.attrs.wide { 2 } else { 1 };
                let ch = if cell.attrs.hidden || cell.ch == '\0' {
                    ' '
                } else {
                    cell.ch
                };
                line.text.push(ch);
                line.cells.push((row, column, width));
                for (_, mark) in combining.iter().filter(|(at, _)| *at == column) {
                    line.text.push(*mark);
                    line.cells.push((row, column, width));
                }
            }
        }
        line
    }

    /// Índice del carácter que ocupa la celda `(row, column)`.
    pub(crate) fn char_at(&self, row: usize, column: usize) -> Option<usize> {
        self.cells.iter().position(|&(at_row, at_column, width)| {
            at_row == row && column >= at_column && column < at_column + width
        })
    }

    /// Reparte el rango de caracteres `[start, end)` en tramos por fila.
    pub(crate) fn spans(&self, start: usize, end: usize) -> Vec<CellSpan> {
        let mut spans: Vec<CellSpan> = Vec::new();
        for &(row, column, width) in self.cells.get(start..end).unwrap_or(&[]) {
            match spans.last_mut() {
                Some(span) if span.row == row => span.end = span.end.max(column + width),
                _ => spans.push(CellSpan {
                    row,
                    start: column,
                    end: column + width,
                }),
            }
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_core::SnapshotCell;

    fn state_with(rows: &[(&str, bool)], cols: usize) -> RenderState {
        let mut state = RenderState::new();
        state.cols = cols;
        state.rows = rows.len();
        state.cells = rows
            .iter()
            .map(|(text, _)| {
                let mut cells: Vec<SnapshotCell> = text
                    .chars()
                    .map(|ch| SnapshotCell {
                        ch,
                        ..SnapshotCell::default()
                    })
                    .collect();
                cells.resize(cols, SnapshotCell::default());
                cells
            })
            .collect();
        state.combining = vec![Vec::new(); rows.len()];
        state.wrapped = rows.iter().map(|(_, wrapped)| *wrapped).collect();
        state
    }

    #[test]
    fn wrapped_rows_join_into_one_line() {
        let state = state_with(
            &[
                ("ver https://ex", true),
                ("ample.com/x", false),
                ("otra", false),
            ],
            14,
        );
        let line = LogicalLine::build(&state, 1);
        assert_eq!(line.last_row, 1);
        assert!(line.text.starts_with("ver https://example.com/x"));
        let start = line.char_at(0, 4).unwrap_or_default();
        let end = start + "https://example.com/x".len();
        assert_eq!(
            line.spans(start, end),
            [
                CellSpan {
                    row: 0,
                    start: 4,
                    end: 14
                },
                CellSpan {
                    row: 1,
                    start: 0,
                    end: 11
                },
            ]
        );
        let last = LogicalLine::build(&state, 2);
        assert_eq!((last.text.trim_end(), last.last_row), ("otra", 2));
    }
}
