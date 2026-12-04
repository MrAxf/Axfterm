//! `TerminalCore`: dueño de `Term` y del parser VTE dentro del hilo parser.

use super::listener::{Listener, WindowMetrics};
use super::parser_thread::{ParserSetup, ResizeRequest};
use super::{SelectionPoint, TerminalEvent, effective_scrollback};
use crate::GridSize;
use crate::osc::OscScanner;
use crate::pty::PtyWriter;
use crate::snapshot::{self, TerminalSnapshot};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Estado del motor: grid, parser VTE, escáner OSC y eventos pendientes.
pub(crate) struct TerminalCore {
    pub(crate) term: Term<Listener>,
    parser: Processor,
    scanner: OscScanner,
    pub(super) events: Rc<RefCell<Vec<TerminalEvent>>>,
    metrics: Arc<Mutex<WindowMetrics>>,
    writer: PtyWriter,
    requested_scrollback: usize,
}

impl TerminalCore {
    pub(crate) fn new(setup: ParserSetup) -> Self {
        let ParserSetup {
            writer,
            palette,
            initial,
            cell_width,
            cell_height,
            restore,
            scrollback,
        } = setup;
        let metrics = Arc::new(Mutex::new(WindowMetrics {
            cols: initial.columns(),
            rows: initial.screen_lines(),
            cell_width,
            cell_height,
        }));
        let events = Rc::new(RefCell::new(Vec::new()));
        let listener = Listener {
            writer: writer.clone(),
            metrics: Arc::clone(&metrics),
            palette,
            events: Rc::clone(&events),
        };
        // La restauración puede traer un ancho distinto al inicial; el tope de
        // memoria se calcula con el ancho real del primer grid.
        let restore_cols = restore
            .as_ref()
            .filter(|restore| !restore.is_empty() && restore.cols() > 0)
            .map(|restore| usize::from(restore.cols()))
            .unwrap_or_else(|| initial.columns());
        let config = Config {
            scrolling_history: effective_scrollback(scrollback, restore_cols),
            ..Default::default()
        };
        let mut parser = Processor::new();
        let term = match restore {
            Some(restore) if !restore.is_empty() && restore.cols() > 0 && restore.rows() > 0 => {
                // El grid se crea con el tamaño inicial del PTY, que en una
                // restauración es el de la instantánea: PTY y motor comparten
                // dimensiones desde el primer byte. El cuadro inicial refluye
                // el historial al hueco real de la ventana.
                let mut term = Term::new(config, &initial, listener);
                // Se reproduce antes de leer el PTY: el historial queda debajo
                // de la salida del shell nuevo.
                parser.advance(&mut term, restore.body());
                // El formato no guarda modos. Un programa que ocultó el cursor
                // (docker compose v5) no debe dejar la terminal sin él al
                // reabrir; el prompt nuevo se dibuja con el cursor visible.
                parser.advance(&mut term, b"\x1b[?25h");
                term.scroll_display(Scroll::Bottom);
                term
            }
            _ => Term::new(config, &initial, listener),
        };

        Self {
            term,
            parser,
            scanner: OscScanner::default(),
            events,
            metrics,
            writer,
            requested_scrollback: scrollback,
        }
    }

    /// Exporta historial y pantalla como instantánea ANSI.
    ///
    /// Si una TUI a pantalla completa (`ALT_SCREEN`) está abierta, se sale a la
    /// pantalla principal antes de capturar y se restaura si hace falta, para
    /// no dejar el cuadro congelado de la TUI al reabrir la terminal.
    pub(crate) fn snapshot(&mut self) -> TerminalSnapshot {
        // Lo visible de la pantalla activa (también la de una TUI) sirve para
        // recuperar el texto que el usuario dejó sin enviar.
        let screen = snapshot::screen_text(self.term.grid());
        let was_alt = self.term.mode().contains(TermMode::ALT_SCREEN);
        if was_alt {
            self.term.swap_alt();
        }
        let snapshot = snapshot::capture(self.term.grid(), snapshot::MAX_SNAPSHOT_BYTES)
            .with_screen_lines(screen);
        if was_alt {
            self.term.swap_alt();
        }
        snapshot
    }

    pub(crate) fn advance(&mut self, bytes: &[u8]) {
        let scan = self.scanner.advance(bytes);
        for reply in scan.replies {
            let _ = self.writer.write(&reply);
        }
        self.events.borrow_mut().extend(scan.events);
        self.parser.advance(&mut self.term, bytes);
    }

    pub(crate) fn resize(&mut self, request: ResizeRequest) {
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.cols = request.cols;
            metrics.rows = request.rows;
            metrics.cell_width = request.cell_width;
            metrics.cell_height = request.cell_height;
        }
        self.term.resize(GridSize::new(request.cols, request.rows));
        // El tope de 32 MiB depende del ancho: al ensanchar se recorta el
        // historial antiguo para no superarlo.
        let limit = effective_scrollback(self.requested_scrollback, request.cols);
        self.term.grid_mut().update_history(limit);
    }

    pub(crate) fn scroll(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    pub(crate) fn select(&mut self, start: SelectionPoint, end: SelectionPoint, block: bool) {
        let cols = self.term.columns();
        let rows = self.term.screen_lines();
        if cols == 0 || rows == 0 {
            return;
        }
        let offset = self.term.grid().display_offset() as i32;
        let mut start_point = Point::new(
            Line(start.row.min(rows - 1) as i32 - offset),
            Column(start.col.min(cols - 1)),
        );
        let mut end_point = Point::new(
            Line(end.row.min(rows - 1) as i32 - offset),
            Column(end.col.min(cols - 1)),
        );
        if start_point > end_point {
            std::mem::swap(&mut start_point, &mut end_point);
        }
        let ty = if block {
            SelectionType::Block
        } else {
            SelectionType::Simple
        };
        let mut selection = Selection::new(ty, start_point, Side::Left);
        selection.update(end_point, Side::Right);
        self.term.selection = Some(selection);
    }

    pub(crate) fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub(crate) fn copy_selection(&mut self) {
        if let Some(text) = self.term.selection_to_string() {
            self.events
                .borrow_mut()
                .push(TerminalEvent::Clipboard(text));
        }
    }

    pub(crate) fn focus(&mut self, focused: bool) {
        if !self.term.mode().contains(TermMode::FOCUS_IN_OUT) {
            return;
        }
        let sequence: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
        let _ = self.writer.write(sequence);
    }

    pub(crate) fn push_event(&self, event: TerminalEvent) {
        self.events.borrow_mut().push(event);
    }
}
