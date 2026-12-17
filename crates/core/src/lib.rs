//! Núcleo de terminal de Axfterm, sin GPUI: PTY, motor VT (alacritty), OSC,
//! snapshots de historial, paleta ANSI y utilidades de rutas y pegado.
//!
//! Frontera de tipos (ADR 0001): `alacritty_terminal` no sale de este crate; la
//! vista (`axf_term_view`) consume `ScreenFrame` y los tipos reexportados aquí.

use alacritty_terminal::grid::Dimensions;

pub mod engine;
pub mod graphics;
pub mod osc;
pub mod palette;
pub mod paste;
pub mod paths;
pub mod pty;
pub mod snapshot;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use engine::{
    Attrs, CellColor, CursorShape, CursorSnapshot, HyperlinkSpan, MARKER_BUCKETS, MAX_MATCHES,
    MatchSpan, ModeFlags, MouseMode, ParserCommand, ParserHandle, ParserSetup, ResizeRequest,
    RowUpdate, ScreenFrame, SearchDirection, SearchFrame, SearchQuery, SearchStatus,
    SelectionPoint, SelectionSpan, SelectionTextRequest, SnapshotCell, SnapshotRequest,
    TerminalEvent, TextRequest, effective_scrollback, spawn_parser,
};
pub use graphics::{GraphicsConfig, ImageId, ImagePixels, ImageSpan};
pub use osc::{ProgramState, ProgramStatus, file_uri_to_path};
pub use palette::{AnsiPalette, Rgb};
pub use paste::normalize_paste;
pub use paths::{
    DropPathStyle, ExecutableKind, executable_kind, format_dropped_paths, quote_path, wsl_unc,
};
pub use pty::{ExitInfo, PtySession, PtySizeSpec, PtyWriter, SpawnSpec, TerminalSession};
pub use snapshot::{MAX_SNAPSHOT_BYTES, SNAPSHOT_VERSION, SnapshotError, TerminalSnapshot};
#[cfg(any(test, feature = "testing"))]
pub use testing::EngineBench;

/// Error de arranque o de hilo del terminal.
#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    /// El PTY no pudo arrancar el programa del perfil.
    #[error("no se pudo iniciar `{program}`: {message}. Revisa el perfil en config.toml.")]
    Spawn {
        /// Ejecutable pedido.
        program: String,
        /// Causa del sistema operativo.
        message: String,
    },
    /// Error del PTY o del shell.
    #[error("PTY: {0}")]
    Pty(String),
    /// Error al crear un hilo.
    #[error("hilo: {0}")]
    Thread(String),
}

/// Dimensiones que entiende `alacritty_terminal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    columns: usize,
    screen_lines: usize,
}

impl GridSize {
    /// Crea un tamaño saneado (mínimo 1x1).
    pub fn new(columns: usize, screen_lines: usize) -> Self {
        Self {
            columns: columns.max(1),
            screen_lines: screen_lines.max(1),
        }
    }
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}
