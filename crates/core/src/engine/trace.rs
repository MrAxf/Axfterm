//! Diagnóstico opt-in del motor. No altera el render normal.
//!
//! - `AXFTERM_TRACE_PTY`: copia cruda de los bytes del PTY.
//! - `AXFTERM_TRACE_CELLS`: volcado del grid en cada `ParserHandle::dump`.
//!
//! El valor `1` escribe en el directorio temporal; cualquier otro valor es la
//! ruta del fichero.

use super::listener::Listener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

/// Ficheros de traza abiertos al arrancar el parser, si se pidieron.
#[derive(Default)]
pub(super) struct Trace {
    pty: Option<File>,
    cells: Option<File>,
    dumps: usize,
}

impl Trace {
    /// Abre las trazas pedidas por variables de entorno.
    pub(super) fn from_env() -> Self {
        Self {
            pty: trace_file("AXFTERM_TRACE_PTY", "axf-pty.vt"),
            cells: trace_file("AXFTERM_TRACE_CELLS", "axf-cells.txt"),
            dumps: 0,
        }
    }

    /// Guarda los bytes crudos del PTY.
    pub(super) fn record_bytes(&mut self, bytes: &[u8]) {
        if let Some(file) = self.pty.as_mut() {
            let _ = file.write_all(bytes);
        }
    }

    /// Vuelca el grid actual si la traza de celdas está activa.
    pub(super) fn dump(&mut self, term: &Term<Listener>) {
        if let Some(file) = self.cells.as_mut() {
            let _ = dump_snapshot(term, file, self.dumps);
            self.dumps += 1;
        }
    }
}

fn trace_file(variable: &str, default_name: &str) -> Option<File> {
    let value = std::env::var_os(variable)?;
    let path = if value == "1" {
        std::env::temp_dir().join(default_name)
    } else {
        PathBuf::from(value)
    };
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)
        .ok()
}

fn dump_snapshot(term: &Term<Listener>, file: &mut File, sequence: usize) -> std::io::Result<()> {
    let rows = term.screen_lines();
    let cols = term.columns();
    let content = term.renderable_content();
    writeln!(
        file,
        "=== snapshot {sequence} {cols}x{rows} ===\ndefaults fg={:?} bg={:?} cursor={:?}\nmode={:?}",
        content.colors[NamedColor::Foreground],
        content.colors[NamedColor::Background],
        content.colors[NamedColor::Cursor],
        content.mode,
    )?;

    let grid = term.grid();
    for line in 0..rows {
        let row = &grid[Line(line as i32)];
        let mut text = String::with_capacity(cols);
        let mut notes = Vec::new();

        for column in 0..cols {
            let cell = &row[Column(column)];
            if !cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                text.push(if cell.flags.contains(Flags::HIDDEN) {
                    ' '
                } else {
                    cell.c
                });
            }

            let custom_color = !matches!(cell.fg, Color::Named(NamedColor::Foreground))
                || !matches!(cell.bg, Color::Named(NamedColor::Background));
            if custom_color || !cell.flags.is_empty() || cell.hyperlink().is_some() {
                notes.push(format!(
                    "{column}:{:?} fg={:?} bg={:?} flags={:?}",
                    cell.c, cell.fg, cell.bg, cell.flags
                ));
            }
        }

        writeln!(file, "row {line:02}: {text}")?;
        if !notes.is_empty() {
            writeln!(file, "  {}", notes.join(" | "))?;
        }
    }

    writeln!(file)?;
    file.flush()
}
