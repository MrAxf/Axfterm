//! Arnés headless del motor para tests y benchmarks.
//!
//! Solo se compila con `cfg(test)` o la feature `testing`; nunca entra en la
//! build de producción.

use crate::GridSize;
use crate::engine::terminal_core::TerminalCore;
use crate::engine::{
    ParserSetup, ResizeRequest, ScreenFrame, SearchDirection, SearchQuery, SelectionPoint,
};
use crate::graphics::GraphicsConfig;
use crate::palette::AnsiPalette;
use crate::pty::PtyWriter;
use crate::snapshot::{self, TerminalSnapshot};
use std::io::Write;
use std::sync::{Arc, Mutex};

/// Historial por defecto del arnés.
const SCROLLBACK_LINES: usize = 10_000;

/// Escritor que guarda en memoria las respuestas del motor al PTY.
#[derive(Clone, Default)]
struct CaptureWriter(Arc<Mutex<Vec<u8>>>);

impl Write for CaptureWriter {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        match self.0.lock() {
            Ok(mut captured) => captured.extend_from_slice(buffer),
            Err(poisoned) => poisoned.into_inner().extend_from_slice(buffer),
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Motor sin hilos ni PTY: alimenta bytes y lee frames de forma síncrona.
pub struct EngineBench {
    core: TerminalCore,
    written: Arc<Mutex<Vec<u8>>>,
}

impl std::fmt::Debug for EngineBench {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EngineBench")
            .finish_non_exhaustive()
    }
}

impl EngineBench {
    /// Crea un motor con un escritor que guarda las respuestas.
    pub fn new(cols: usize, rows: usize, cell_width: u16, cell_height: u16) -> Self {
        Self::with_scrollback(cols, rows, cell_width, cell_height, SCROLLBACK_LINES)
    }

    /// Motor con un historial explícito, para probar el tope de memoria.
    pub fn with_scrollback(
        cols: usize,
        rows: usize,
        cell_width: u16,
        cell_height: u16,
        scrollback: usize,
    ) -> Self {
        Self::build(
            cols,
            rows,
            cell_width,
            cell_height,
            scrollback,
            GraphicsConfig::default(),
        )
    }

    /// Motor con opciones de imágenes explícitas.
    pub fn with_graphics(
        cols: usize,
        rows: usize,
        cell_width: u16,
        cell_height: u16,
        graphics: GraphicsConfig,
    ) -> Self {
        Self::build(
            cols,
            rows,
            cell_width,
            cell_height,
            SCROLLBACK_LINES,
            graphics,
        )
    }

    fn build(
        cols: usize,
        rows: usize,
        cell_width: u16,
        cell_height: u16,
        scrollback: usize,
        graphics: GraphicsConfig,
    ) -> Self {
        let written = Arc::new(Mutex::new(Vec::new()));
        let setup = ParserSetup {
            writer: PtyWriter::new(Box::new(CaptureWriter(Arc::clone(&written)))),
            palette: AnsiPalette::placeholder(),
            initial: GridSize::new(cols, rows),
            cell_width,
            cell_height,
            restore: None,
            scrollback,
            graphics,
        };
        Self {
            core: TerminalCore::new(setup),
            written,
        }
    }

    /// Motor que arranca con una instantánea restaurada.
    pub fn from_snapshot(
        snapshot: TerminalSnapshot,
        cols: usize,
        rows: usize,
        cell_width: u16,
        cell_height: u16,
    ) -> Self {
        let written = Arc::new(Mutex::new(Vec::new()));
        let setup = ParserSetup {
            writer: PtyWriter::new(Box::new(CaptureWriter(Arc::clone(&written)))),
            palette: AnsiPalette::placeholder(),
            initial: GridSize::new(cols, rows),
            cell_width,
            cell_height,
            restore: Some(snapshot),
            scrollback: SCROLLBACK_LINES,
            graphics: GraphicsConfig::default(),
        };
        Self {
            core: TerminalCore::new(setup),
            written,
        }
    }

    /// Bytes que el motor escribió de vuelta (respuestas DSR, OSC 7501, etc.).
    pub fn written(&self) -> Vec<u8> {
        match self.written.lock() {
            Ok(captured) => captured.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Texto de la pantalla activa o de sus últimas líneas.
    pub fn text(&self, lines: Option<usize>) -> String {
        self.core.text(lines)
    }

    /// Exporta el estado actual para probar el roundtrip.
    pub fn snapshot(&mut self) -> TerminalSnapshot {
        self.core.snapshot()
    }

    /// Exporta con un tope de bytes explícito para probar el recorte.
    pub fn snapshot_with_limit(&self, limit: usize) -> TerminalSnapshot {
        snapshot::capture(self.core.term.grid(), limit)
    }

    /// Alimenta bytes al parser.
    pub fn advance(&mut self, bytes: &[u8]) {
        self.core.advance(bytes);
    }

    /// Cambia de tamaño.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.core.resize(ResizeRequest {
            cols,
            rows,
            cell_width: 8,
            cell_height: 16,
        });
    }

    /// Desplaza el viewport.
    pub fn scroll(&mut self, delta: i32) {
        self.core.scroll(delta);
    }

    /// Selecciona y devuelve el texto copiado.
    pub fn select_and_copy(
        &mut self,
        start: SelectionPoint,
        end: SelectionPoint,
        block: bool,
    ) -> Option<String> {
        self.core.select(start, end, block);
        self.core.term.selection_to_string()
    }

    /// Construye un frame completo.
    pub fn frame(&mut self) -> ScreenFrame {
        self.core.frame(true, 0)
    }

    /// Abre o cambia la búsqueda.
    pub fn search(&mut self, query: &SearchQuery) {
        self.core.search_set(query);
    }

    /// Salta a la coincidencia siguiente o anterior.
    pub fn search_step(&mut self, direction: SearchDirection) {
        self.core.search_step(direction);
    }

    /// Pide un recuento para el próximo frame.
    pub fn search_recount(&mut self) {
        self.core.search_recount();
    }

    /// Cierra la búsqueda.
    pub fn search_clear(&mut self) {
        self.core.search_clear();
    }

    /// Desplazamiento actual del viewport hacia el historial.
    pub fn display_offset(&self) -> usize {
        self.core.term.grid().display_offset()
    }
}
