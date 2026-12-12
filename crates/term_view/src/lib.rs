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
//! - `links`: URLs y rutas clicables (detección, filas unidas, resolución).
//! - `cursor_blink` / `scrollbar`: parpadeo del cursor y scrollbar overlay (puros).
//! - `palette`: proyección de la paleta del tema a la del motor.

mod cursor_blink;
mod debug;
mod element;
mod ime;
mod input;
mod links;
mod mouse_encoding;
mod options;
mod palette;
mod render_state;
mod scrollbar;
mod signal;
mod view;

pub use links::{LinkContext, LinkSettings};
pub use options::{TerminalOptions, TerminalStyle, terminal_font_features};
pub use palette::ansi_palette;
pub use signal::{LinkTarget, OpenLink, TerminalSignal, TerminalViewEvent};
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
        SendBacktab,
        /// Modo pistas: etiqueta los enlaces visibles para abrirlos o
        /// copiarlos con el teclado.
        SelectLink
    ]
);

/// Contexto de keybindings de una terminal enfocada.
pub const TERMINAL_CONTEXT: &str = "Terminal";

/// Tope de un pegado (ADR 0005): más grande se rechaza con aviso.
const MAX_PASTE_BYTES: usize = 1024 * 1024;
