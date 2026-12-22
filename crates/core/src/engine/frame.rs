//! Traducción del damage de alacritty a `ScreenFrame`.

use super::terminal_core::TerminalCore;
use super::{
    CursorShape, CursorSnapshot, HyperlinkSpan, ModeFlags, MouseMode, RowUpdate, ScreenFrame,
    SelectionSpan,
};
use crate::graphics::{PLACEHOLDER, placement};
use crate::snapshot;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::selection::SelectionRange;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{TermDamage, TermMode};
use alacritty_terminal::vte::ansi::CursorShape as AlacrittyCursor;

impl TerminalCore {
    /// Construye el frame del lote: filas dañadas (o todas si `force_full`),
    /// cursor, modos, selección y eventos acumulados.
    pub(crate) fn frame(&mut self, force_full: bool, bytes: usize) -> ScreenFrame {
        let rows = self.term.screen_lines();
        let cols = self.term.columns();

        let display_offset = self.term.grid().display_offset();
        let history_size = self.term.grid().history_size();
        // Con historial visible el damage parcial no basta: hay que releer el
        // viewport completo. Es barato comparado con el flujo normal.
        let force_full = force_full || display_offset > 0 || std::mem::take(&mut self.full_damage);

        let (full, lines) = if force_full {
            (true, (0..rows).collect::<Vec<_>>())
        } else {
            let damage = self.term.damage();
            match damage {
                TermDamage::Full => (true, (0..rows).collect::<Vec<_>>()),
                TermDamage::Partial(iterator) => {
                    let mut damaged = vec![false; rows];
                    for bounds in iterator {
                        if bounds.line < rows {
                            damaged[bounds.line] = true;
                        }
                    }
                    (
                        false,
                        damaged
                            .iter()
                            .enumerate()
                            .filter_map(|(line, damaged)| damaged.then_some(line))
                            .collect(),
                    )
                }
            }
        };
        self.term.reset_damage();

        let (mode, cursor, selection) = {
            let content = self.term.renderable_content();
            let mouse_mode = if content.mode.contains(TermMode::MOUSE_MOTION) {
                MouseMode::Motion
            } else if content.mode.contains(TermMode::MOUSE_DRAG) {
                MouseMode::Drag
            } else if content.mode.contains(TermMode::MOUSE_REPORT_CLICK) {
                MouseMode::Click
            } else {
                MouseMode::Off
            };
            let mode = ModeFlags {
                bracketed_paste: content.mode.contains(TermMode::BRACKETED_PASTE),
                app_cursor: content.mode.contains(TermMode::APP_CURSOR),
                alt_screen: content.mode.contains(TermMode::ALT_SCREEN),
                show_cursor: content.mode.contains(TermMode::SHOW_CURSOR),
                focus_in_out: content.mode.contains(TermMode::FOCUS_IN_OUT),
                mouse_mode,
                sgr_mouse: content.mode.contains(TermMode::SGR_MOUSE),
                utf8_mouse: content.mode.contains(TermMode::UTF8_MOUSE),
                alternate_scroll: content.mode.contains(TermMode::ALTERNATE_SCROLL),
            };
            let cursor = match content.cursor.shape {
                AlacrittyCursor::Hidden => None,
                shape => {
                    let line = content.cursor.point.line.0 + display_offset as i32;
                    let column = content.cursor.point.column.0;
                    if line >= 0 && (line as usize) < rows && column < cols {
                        Some(CursorSnapshot {
                            line: line as usize,
                            column,
                            shape: match shape {
                                AlacrittyCursor::Underline => CursorShape::Underline,
                                AlacrittyCursor::Beam => CursorShape::Beam,
                                // La que pone `terminal_core` por defecto.
                                AlacrittyCursor::HollowBlock => CursorShape::Default,
                                _ => CursorShape::Block,
                            },
                        })
                    } else {
                        None
                    }
                }
            };
            let selection = selection_span(content.selection, rows, cols, display_offset);
            (mode, cursor, selection)
        };

        let grid = self.term.grid();
        let updates = lines
            .into_iter()
            .map(|line| {
                let grid_line = Line(line as i32 - display_offset as i32);
                let row = &grid[grid_line];
                let cells = (0..cols)
                    .map(|column| {
                        let mut cell = snapshot::snapshot_cell(&row[Column(column)]);
                        // Los placeholders de imagen no se pintan como texto.
                        if cell.ch == PLACEHOLDER {
                            cell.ch = ' ';
                        }
                        cell
                    })
                    .collect();
                RowUpdate {
                    line,
                    cells,
                    combining: collect_combining(row, cols),
                    links: collect_links(row, cols),
                    images: self.graphics.row_spans(row, cols),
                    wrapped: cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE),
                }
            })
            .collect();

        let search = self.search_frame();
        let events = std::mem::take(&mut *self.events.borrow_mut());

        ScreenFrame {
            cols,
            rows,
            bytes,
            full,
            updates,
            cursor,
            mode,
            display_offset,
            history_size,
            selection,
            search,
            events,
        }
    }
}

fn selection_span(
    selection: Option<SelectionRange>,
    rows: usize,
    cols: usize,
    display_offset: usize,
) -> Option<SelectionSpan> {
    let selection = selection?;
    if rows == 0 || cols == 0 {
        return None;
    }
    let offset = display_offset as i32;
    let start_line = selection.start.line.0 + offset;
    let end_line = selection.end.line.0 + offset;
    if end_line < 0 || start_line >= rows as i32 {
        return None;
    }

    let start_clamped_top = start_line < 0;
    let end_clamped_bottom = end_line >= rows as i32;
    let start_line = start_line.clamp(0, rows as i32 - 1) as usize;
    let end_line = end_line.clamp(0, rows as i32 - 1) as usize;
    let start_col = if start_clamped_top {
        0
    } else {
        selection.start.column.0.min(cols - 1)
    };
    let end_col = if end_clamped_bottom {
        cols - 1
    } else {
        selection.end.column.0.min(cols - 1)
    };

    Some(SelectionSpan {
        start_line,
        start_col,
        end_line,
        end_col,
        block: selection.is_block,
    })
}

fn collect_links(row: &alacritty_terminal::grid::Row<Cell>, cols: usize) -> Vec<HyperlinkSpan> {
    let mut links: Vec<HyperlinkSpan> = Vec::new();
    for column in 0..cols {
        let Some(link) = row[Column(column)].hyperlink() else {
            continue;
        };
        let uri = link.uri();
        // Las celdas de imagen usan hipervínculos internos: no son enlaces.
        if uri.starts_with(placement::URI_PREFIX) {
            continue;
        }
        match links.last_mut() {
            Some(last) if last.end == column && last.uri.as_str() == uri => last.end += 1,
            _ => links.push(HyperlinkSpan {
                start: column,
                end: column + 1,
                uri: uri.to_owned(),
            }),
        }
    }
    links
}

fn collect_combining(row: &alacritty_terminal::grid::Row<Cell>, cols: usize) -> Vec<(usize, char)> {
    let mut combining = Vec::new();
    for column in 0..cols {
        let cell = &row[Column(column)];
        // Los diacríticos de un placeholder son datos, no texto.
        if cell.c == PLACEHOLDER {
            continue;
        }
        if let Some(chars) = cell.zerowidth() {
            for ch in chars {
                combining.push((column, *ch));
            }
        }
    }
    combining
}
