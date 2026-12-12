//! Opciones de arranque y estilo visual de una terminal.

use axf_core::{GraphicsConfig, TerminalSnapshot};
use axf_ui::gpui::{Hsla, Pixels, SharedString};
use axf_ui::theme::TerminalPalette;
use std::time::Duration;

/// Estilo visual de una terminal: fuente, paleta y marco.
///
/// La app lo construye desde el tema y la config activos; cambiarlo con
/// `TerminalView::update_style` recalcula métricas sin recrear el PTY.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalStyle {
    /// Familia monoespaciada.
    pub font_family: SharedString,
    /// Cadena de fallback (Nerd Font, emoji, CJK).
    pub fallbacks: Vec<SharedString>,
    /// Tamaño de fuente.
    pub font_size: Pixels,
    /// Altura de línea explícita; `None` usa la natural del glifo.
    pub line_height: Option<Pixels>,
    /// Paleta ANSI y colores base (`axf_ui::theme::terminal_palette(cx)`).
    pub palette: TerminalPalette,
    /// Fondo del área de terminal.
    pub background: Hsla,
    /// Borde del área de terminal; `None` lo oculta.
    pub border: Option<Hsla>,
    /// Padding interior derivado del tamaño de fuente.
    pub padding: Pixels,
    /// Radio de las esquinas inferiores (la vista vive al pie de una tarjeta
    /// redondeada); debe ser menor que `padding`.
    pub radius: Pixels,
    /// Medio periodo del parpadeo del cursor; `None` lo desactiva.
    pub cursor_blink: Option<Duration>,
    /// Ancho de la scrollbar overlay en reposo y con el ratón encima.
    pub scrollbar_width: (Pixels, Pixels),
}

/// Opciones de arranque de una terminal.
#[derive(Clone, Debug, Default)]
pub struct TerminalOptions {
    /// Historial previo que se reproduce antes de leer el PTY.
    pub restore: Option<TerminalSnapshot>,
    /// Líneas de scrollback pedidas por la configuración.
    pub scrollback: usize,
    /// Llevar el foco de teclado a la terminal al crearla.
    pub focus: bool,
    /// Imágenes en línea (Sixel y kitty graphics).
    pub graphics: GraphicsConfig,
}
