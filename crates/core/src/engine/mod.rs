//! Motor VT: hilo parser que posee `Term` y publica filas dañadas a la UI.
//!
//! El hilo de UI nunca toca `alacritty_terminal`. El parser recibe bytes y
//! comandos por un canal acotado, aplica el damage y envía un `ScreenFrame` con
//! las filas que cambiaron. Los tipos de alacritty quedan confinados en este
//! crate (ADR 0001).
//!
//! - [`terminal_core`]: `TerminalCore`, dueño de `Term` y del parser VTE.
//! - [`frame`]: traducción del damage a `ScreenFrame`.
//! - [`parser_thread`]: hilo parser, lotes de comandos y `ParserHandle`.
//! - [`listener`]: puente de eventos de alacritty (respuestas al PTY).
//! - [`search`]: búsqueda en pantalla + historial (M15).
//! - [`text`]: texto plano de la pantalla y su historial.
//! - [`trace`]: volcados de diagnóstico opt-in por variables de entorno.

use crate::graphics::{ImageId, ImagePixels, ImageSpan};
use crate::osc::ProgramStatus;
use crate::pty::ExitInfo;
use alacritty_terminal::term::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

mod frame;
mod listener;
mod parser_thread;
mod search;
pub(crate) mod terminal_core;
mod text;
mod trace;

pub use parser_thread::{
    ParserCommand, ParserHandle, ParserSetup, ResizeRequest, SelectionTextRequest, SnapshotRequest,
    TextRequest, spawn_parser,
};
pub use search::{
    MARKER_BUCKETS, MAX_MATCHES, MatchSpan, SearchDirection, SearchFrame, SearchQuery, SearchStatus,
};

/// Tope de memoria del historial por terminal (ADR 0005).
const MAX_SCROLLBACK_BYTES: usize = 32 * 1024 * 1024;

/// Líneas de historial efectivas para `cols` columnas, respetando el tope de
/// 32 MiB por terminal (ADR 0005). El resto de la memoria del motor (grid,
/// parser, cachés de render) no entra en este cálculo.
pub fn effective_scrollback(requested: usize, cols: usize) -> usize {
    if requested == 0 || cols == 0 {
        return 0;
    }
    let per_line = cols.saturating_mul(std::mem::size_of::<Cell>()).max(1);
    requested.min(MAX_SCROLLBACK_BYTES / per_line)
}

/// Evento del motor que la UI consume junto al frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// Título de ventana pedido por la aplicación (`OSC 0/2`).
    Title(Option<String>),
    /// Directorio de trabajo (`OSC 7`).
    Cwd(PathBuf),
    /// Campana (`BEL`).
    Bell,
    /// Notificación de la aplicación (`OSC 9/777/1337`).
    Attention(Option<String>),
    /// Estado reportado por un programa con OSC 7501.
    ProgramStatus(ProgramStatus),
    /// Forma del puntero pedida por la aplicación (`OSC 22`).
    MouseCursor(String),
    /// Texto que debe ir al portapapeles.
    Clipboard(String),
    /// El proceso terminó; `None` si el PTY cerró sin código.
    Exited(Option<ExitInfo>),
    /// Error recuperable del motor que merece mostrarse.
    Error(String),
    /// Imagen nueva: llega una vez, antes del primer frame que la muestra.
    ImageAdded(Arc<ImagePixels>),
    /// Imágenes que ya no se mostrarán: la UI suelta sus texturas.
    ImagesEvicted(Vec<ImageId>),
}

/// Punto del viewport para selecciones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionPoint {
    /// Fila visible (0 = arriba).
    pub row: usize,
    /// Columna visible.
    pub col: usize,
}

/// Color de una celda tal como lo pidió la aplicación.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellColor {
    /// Foreground o background por defecto, según el canal.
    #[default]
    Default,
    /// Color de la paleta de 256 entradas.
    Indexed(u8),
    /// Color RGB empaquetado como `0xRRGGBB`.
    Rgb(u32),
}

/// Atributos SGR de una celda.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs {
    /// Negrita.
    pub bold: bool,
    /// Atenuado.
    pub dim: bool,
    /// Cursiva.
    pub italic: bool,
    /// Subrayado (cualquier variante).
    pub underline: bool,
    /// Colores invertidos.
    pub reverse: bool,
    /// Tachado.
    pub strikethrough: bool,
    /// Texto oculto (se pinta como espacio).
    pub hidden: bool,
    /// Celda que continúa un carácter ancho; no se pinta texto.
    pub wide_spacer: bool,
    /// Carácter ancho (ocupa dos columnas).
    pub wide: bool,
}

/// Celda visible del grid, sin tipos de alacritty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SnapshotCell {
    /// Carácter visible.
    pub ch: char,
    /// Color de primer plano.
    pub fg: CellColor,
    /// Color de fondo.
    pub bg: CellColor,
    /// Atributos SGR.
    pub attrs: Attrs,
}

impl Default for SnapshotCell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: CellColor::Default,
            bg: CellColor::Default,
            attrs: Attrs::default(),
        }
    }
}

/// Hipervínculo OSC 8 dentro de una fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyperlinkSpan {
    /// Columna inicial (inclusive).
    pub start: usize,
    /// Columna final (exclusive).
    pub end: usize,
    /// URI tal como la entregó la aplicación.
    pub uri: String,
}

/// Fila del viewport que cambió.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowUpdate {
    /// Índice de fila en el viewport (0 = arriba).
    pub line: usize,
    /// Celdas de la fila.
    pub cells: Vec<SnapshotCell>,
    /// Combinaciones Unicode que se añaden después del carácter base.
    pub combining: Vec<(usize, char)>,
    /// Hipervínculos de la fila.
    pub links: Vec<HyperlinkSpan>,
    /// Tramos cubiertos por imágenes en línea.
    pub images: Vec<ImageSpan>,
    /// La fila sigue en la siguiente por ajuste de línea (no hubo salto real).
    pub wrapped: bool,
}

/// Forma del cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    /// Ningún programa ha pedido una (`DECSCUSR`): vale la de los ajustes.
    Default,
    /// Bloque.
    Block,
    /// Barra vertical.
    Beam,
    /// Subrayado.
    Underline,
    /// Bloque hueco.
    HollowBlock,
}

/// Cursor visible en coordenadas del viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorSnapshot {
    /// Fila del viewport.
    pub line: usize,
    /// Columna.
    pub column: usize,
    /// Forma.
    pub shape: CursorShape,
}

/// Selección visible en coordenadas del viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionSpan {
    /// Fila inicial.
    pub start_line: usize,
    /// Columna inicial (inclusive).
    pub start_col: usize,
    /// Fila final.
    pub end_line: usize,
    /// Columna final (inclusive).
    pub end_col: usize,
    /// Selección rectangular.
    pub block: bool,
}

/// Tracking de ratón pedido por la aplicación.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    /// Sin tracking; el clic pertenece a Axfterm.
    #[default]
    Off,
    /// Solo pulsación y liberación (DECSET 1000).
    Click,
    /// Pulsación, liberación y arrastre con botón (DECSET 1002).
    Drag,
    /// Todo movimiento (DECSET 1003).
    Motion,
}

/// Modos de terminal relevantes para la vista.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeFlags {
    /// La aplicación pide bracketed paste.
    pub bracketed_paste: bool,
    /// Flechas en modo aplicación (`ESC O A`).
    pub app_cursor: bool,
    /// Pantalla alternativa activa.
    pub alt_screen: bool,
    /// Cursor visible.
    pub show_cursor: bool,
    /// La aplicación pide reportar foco (DECSET 1004).
    pub focus_in_out: bool,
    /// Tracking de ratón solicitado.
    pub mouse_mode: MouseMode,
    /// Codificación SGR 1006 (`ESC [ < ... M`).
    pub sgr_mouse: bool,
    /// Coordenadas de ratón en UTF-8 (X10 extendido).
    pub utf8_mouse: bool,
    /// La rueda reenvía flechas en pantalla alternativa (DECSET 1007).
    pub alternate_scroll: bool,
}

/// Cuadro que el parser publica a la UI tras cada lote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenFrame {
    /// Columnas del grid.
    pub cols: usize,
    /// Filas del grid.
    pub rows: usize,
    /// Bytes de salida procesados en este lote (actividad para agentes).
    pub bytes: usize,
    /// Si es cierto, `updates` contiene todas las filas y la cache se invalida.
    pub full: bool,
    /// Filas cambiadas.
    pub updates: Vec<RowUpdate>,
    /// Cursor visible, si lo hay.
    pub cursor: Option<CursorSnapshot>,
    /// Modos activos.
    pub mode: ModeFlags,
    /// Líneas desplazadas hacia el historial.
    pub display_offset: usize,
    /// Líneas totales en el historial.
    pub history_size: usize,
    /// Selección visible.
    pub selection: Option<SelectionSpan>,
    /// Búsqueda abierta: coincidencias visibles y recuento.
    pub search: Option<SearchFrame>,
    /// Eventos ocurridos en este lote.
    pub events: Vec<TerminalEvent>,
}
