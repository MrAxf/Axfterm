//! Vista GPUI de terminal: `TerminalView` (entidad), `TerminalElement`
//! (render del grid), entrada de teclado, IME, ratón y selección.
//!
//! El motor VT y el PTY viven en `axf_core`; aquí solo se aplican frames
//! (`ScreenFrame`) y se traduce la entrada a bytes del PTY.
//!
//! Módulos:
//! - `view`: la entidad `TerminalView`, su ciclo de vida y sus manejadores.
//! - `element`: `TerminalElement`, métricas de celda y pintado.
//! - `render_state`: filas compartidas entre vista y elemento + caché de shaping.
//! - `input` / `mouse_encoding` / `ime`: codificación pura de teclado, ratón e IME.
//! - `url`: detección de URLs en una fila.
//! - `cursor_blink` / `scrollbar`: parpadeo del cursor y scrollbar overlay (puros).
//! - `palette`: proyección de la paleta del tema a la del motor.

mod cursor_blink;
mod debug;
mod element;
mod ime;
mod input;
mod mouse_encoding;
mod options;
mod palette;
mod render_state;
mod scrollbar;
mod signal;
mod url;
mod view;

pub use options::{TerminalOptions, TerminalStyle};
pub use palette::ansi_palette;
pub use signal::{TerminalSignal, TerminalViewEvent};
pub use view::TerminalView;

use axf_ui::gpui;

gpui::actions!(
    axfterm_terminal,
    [
        /// Copia la selección al portapapeles.
        CopySelection,
        /// Pega el portapapeles en el PTY.
        PasteSelection,
        /// Envía Tab al PTY aunque la app tenga Tab enlazado.
        SendTab,
        /// Envía Shift+Tab (`CSI Z`) al PTY.
        SendBacktab
    ]
);

/// Contexto de keybindings de una terminal enfocada.
pub const TERMINAL_CONTEXT: &str = "Terminal";

/// Tope de un pegado (ADR 0005): más grande se rechaza con aviso.
const MAX_PASTE_BYTES: usize = 1024 * 1024;
