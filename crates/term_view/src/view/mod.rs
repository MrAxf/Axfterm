//! `TerminalView`: entidad GPUI de una terminal y su API pública.
//!
//! - `lifecycle`: arranque del PTY y del parser, bucle de frames y cierre.
//! - `events`: traducción de `TerminalEvent` del motor a señales para la app.
//! - `keyboard`: teclas, acciones y pegado.
//! - `input_handler`: IME (`EntityInputHandler`) y su ancla en el árbol.
//! - `mouse`: ratón → celda, selección, reporting y rueda.
//! - `links`: enlaces bajo el ratón, resolución, resaltado y apertura.
//! - `hints`: modo pistas para abrir o copiar enlaces con el teclado.
//! - `find`: barra de búsqueda en el scrollback y su enlace con el motor.
//! - `file_drop`: rutas soltadas sobre la terminal.
//! - `render`: árbol de la vista; `overlay`: avisos sobre el grid.
//! - `scrollbar`: scrollbar overlay (visibilidad, hover y arrastre).
//!
//! El estado de filas vive en un `Rc<RefCell<RenderState>>` compartido con el
//! `TerminalElement`. El hilo parser es el único que interpreta VT; aquí solo
//! se aplican frames y se shapea lo dañado.

mod events;
mod file_drop;
mod find;
mod hints;
mod input_handler;
mod keyboard;
mod lifecycle;
mod links;
mod mouse;
mod overlay;
mod render;
mod scrollbar;

use crate::cursor_blink::CursorBlink;
use crate::debug::DebugRender;
use crate::element::{GridGeometry, Metrics};
use crate::ime::ImeState;
use crate::links::{LinkCache, LinkContext, LinkSettings};
use crate::options::TerminalStyle;
use crate::render_state::RenderState;
use crate::signal::{TerminalSignal, TerminalViewEvent};
use axf_core::{
    ExitInfo, ParserHandle, SelectionPoint, SnapshotRequest, TerminalSession, TextRequest,
    normalize_paste,
};
use axf_ui::gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, Modifiers, Pixels, Point,
    Subscription, Task, Window,
};
use hints::HintMode;
use links::{HoverLink, PendingOpen};
use scrollbar::ScrollbarState;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

/// Terminal con su PTY, parser y estado de render.
pub struct TerminalView {
    focus: FocusHandle,
    session: Option<TerminalSession>,
    parser: Option<ParserHandle>,
    state: Rc<RefCell<RenderState>>,
    metrics: Metrics,
    style: TerminalStyle,
    geometry: Option<GridGeometry>,
    /// Caja del grid en la ventana (hit-test de la scrollbar).
    grid_bounds: Option<Bounds<Pixels>>,
    /// Último tamaño pedido: `(columnas, filas, ancho, alto de celda)`.
    requested_grid: Option<(usize, usize, u16, u16)>,
    error: Option<String>,
    notice: Option<String>,
    /// Dónde se resuelven las rutas relativas de los enlaces.
    link_context: LinkContext,
    /// Botón del aviso de fin de proceso, si la app lo pide.
    restart_label: Option<&'static str>,
    link_settings: LinkSettings,
    /// Existencia de rutas comprobada hace poco.
    link_cache: LinkCache,
    /// Enlace resaltado bajo el ratón (gesto activo y destino resuelto).
    hover_link: Option<HoverLink>,
    /// Clic sobre una ruta que aún se está comprobando.
    pending_open: Option<PendingOpen>,
    /// Clic sin `Ctrl` sobre un enlace (`link_require_ctrl = false`): se abre
    /// al soltar si no hubo arrastre.
    pending_link_click: Option<Point<Pixels>>,
    /// Última posición del ratón sobre el grid y modificadores.
    last_mouse: (Option<Point<Pixels>>, Modifiers),
    /// Modo pistas activo.
    hints: Option<HintMode>,
    /// Barra de búsqueda abierta.
    find: Option<find::FindState>,
    title: Option<String>,
    cwd: Option<PathBuf>,
    pid: Option<u32>,
    signals: Vec<TerminalSignal>,
    debug: DebugRender,
    ime: ImeState,
    selection_anchor: Option<SelectionPoint>,
    selection_dragging: bool,
    selection_moved: bool,
    /// Un arrastre (archivos o pestaña) está sobre la terminal.
    drag_hover: bool,
    blink: CursorBlink,
    scrollbar: ScrollbarState,
    _blink: Option<Task<()>>,
    _scrollbar_fade: Option<Task<()>>,
    _focus_in: Option<Subscription>,
    _focus_out: Option<Subscription>,
    _pump: Option<Task<()>>,
}

impl EventEmitter<TerminalViewEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalView {
    /// Título anunciado por la shell (`OSC 0/2`), si lo hay.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Tamaño actual del grid en celdas `(columnas, filas)`.
    pub fn grid_size(&self) -> (usize, usize) {
        let state = self.state.borrow();
        (state.cols, state.rows)
    }

    /// Último cwd anunciado por la shell (`OSC 7`).
    pub fn cwd(&self) -> Option<&PathBuf> {
        self.cwd.as_ref()
    }

    /// Error de arranque o del parser, para que la app ofrezca acciones.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Programa que arrancó el PTY (`pwsh`, `cmd`, etc.), si hay sesión.
    pub fn program(&self) -> Option<&str> {
        self.session.as_ref().map(TerminalSession::program)
    }

    /// PID raíz del PTY, si el sistema lo expuso (escáner de agentes).
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// `true` mientras el proceso del PTY sigue vivo.
    pub fn is_running(&self) -> bool {
        self.session.is_some() && !self.state.borrow().ended
    }

    /// Instante del último bloque de salida recibido.
    pub fn last_output_at(&self) -> Option<Instant> {
        self.state.borrow().last_output
    }

    /// Instante de la última salida no provocada por la entrada del usuario
    /// (excluye el eco del teclado y el redibujado que provoca): la señal de
    /// actividad propia del programa.
    pub fn last_unprompted_output_at(&self) -> Option<Instant> {
        self.state.borrow().last_unprompted_output
    }

    /// Estado de salida, si el proceso ya terminó.
    pub fn exit_info(&self) -> Option<ExitInfo> {
        self.state.borrow().exited
    }

    /// Código de salida, si el proceso ya terminó.
    pub fn exit_code(&self) -> Option<u32> {
        self.state.borrow().exited.and_then(|info| info.code)
    }

    /// Retira y devuelve las señales pendientes (agentes, pestañas, título).
    pub fn take_signals(&mut self) -> Vec<TerminalSignal> {
        std::mem::take(&mut self.signals)
    }

    /// Lleva el foco de teclado a la terminal.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus.focus(window, cx);
    }

    /// Pide una instantánea del buffer para guardarla al cerrar.
    pub fn request_snapshot(&self) -> Option<SnapshotRequest> {
        self.parser.as_ref().and_then(ParserHandle::snapshot)
    }

    /// Pide el texto de la pantalla (`None`) o de sus últimas `lines` líneas,
    /// con historial. No altera lo que se ve.
    pub fn request_text(&self, lines: Option<usize>) -> Option<TextRequest> {
        self.parser.as_ref()?.read_text(lines)
    }

    /// `true` si la aplicación pidió las flechas en modo aplicación.
    pub fn app_cursor(&self) -> bool {
        self.state.borrow().mode.app_cursor
    }

    /// `true` si la aplicación ocupa la pantalla alternativa.
    pub fn alt_screen(&self) -> bool {
        self.state.borrow().mode.alt_screen
    }

    /// Escribe bytes crudos en el PTY (sin normalizar).
    pub fn write(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(writer) = self.session.as_ref().and_then(TerminalSession::writer) {
            self.state.borrow_mut().last_input = Some(Instant::now());
            let _ = writer.write(bytes);
        }
    }

    /// Envía una línea de comando al PTY terminada en retorno de carro.
    pub fn send_command(&self, command: &str) {
        let command = command.trim();
        if command.is_empty() || !self.is_running() {
            return;
        }
        let mut bytes = Vec::with_capacity(command.len() + 1);
        bytes.extend_from_slice(command.as_bytes());
        bytes.push(b'\r');
        self.write(&bytes);
    }

    /// Pega texto como lo haría el usuario: tope de tamaño, normalización de
    /// saltos y bracketed paste si la aplicación lo pidió.
    pub fn paste(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        if text.len() > crate::MAX_PASTE_BYTES {
            self.notice = Some(format!(
                "Pegado rechazado: {} bytes (máximo 1 MiB). Usa un archivo.",
                text.len()
            ));
            cx.notify();
            return;
        }
        let bracketed = self.state.borrow().mode.bracketed_paste;
        let bytes = normalize_paste(text, bracketed);
        self.scroll_to_bottom();
        self.clear_selection();
        self.write(&bytes);
        cx.notify();
    }

    /// Aplica un tema, fuente o escala nuevos sin recrear el PTY.
    pub fn update_style(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        style: TerminalStyle,
    ) {
        if self.style == style {
            return;
        }
        self.metrics = Metrics::new(window, &style);
        self.blink.set_interval(style.cursor_blink);
        {
            let mut state = self.state.borrow_mut();
            state.set_default_shape(style.cursor_shape);
            state.invalidate_caches();
        }
        self.style = style;
        self.geometry = None;
        self.requested_grid = None;
        cx.notify();
    }

    fn scroll_to_bottom(&self) {
        if let Some(parser) = &self.parser {
            parser.scroll_to_bottom();
        }
    }

    fn clear_selection(&mut self) {
        self.selection_anchor = None;
        self.selection_dragging = false;
        self.selection_moved = false;
        if self.state.borrow().selection.is_some()
            && let Some(parser) = &self.parser
        {
            parser.clear_selection();
        }
    }
}

impl std::fmt::Debug for TerminalView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TerminalView")
            .field("error", &self.error)
            .field("requested_grid", &self.requested_grid)
            .field("cwd", &self.cwd)
            .field("pid", &self.pid)
            .finish_non_exhaustive()
    }
}
