//! Hilo parser: recibe bytes del PTY y comandos de la vista por un canal
//! acotado, los procesa por lotes y publica un `ScreenFrame` por lote.

use super::search::{SearchDirection, SearchQuery};
use super::terminal_core::TerminalCore;
use super::trace::Trace;
use super::{ScreenFrame, SelectionPoint, TerminalEvent};
use crate::graphics::GraphicsConfig;
use crate::palette::AnsiPalette;
use crate::pty::{ExitInfo, PtyWriter};
use crate::snapshot::TerminalSnapshot;
use crate::{GridSize, TerminalError};
use std::thread;

/// Bytes máximos que se agrupan en un lote antes de publicar un frame.
const BATCH_LIMIT: usize = 256 * 1024;

/// Comando que recibe el hilo parser.
#[derive(Debug)]
pub enum ParserCommand {
    /// Bytes de salida del PTY.
    Bytes(Vec<u8>),
    /// Cambio de tamaño del grid y de la celda en píxeles.
    Resize(ResizeRequest),
    /// Desplazamiento relativo del viewport (`+` hacia el historial).
    Scroll(i32),
    /// Volver al final del scrollback.
    ScrollToBottom,
    /// Definir una selección en coordenadas del viewport.
    Select {
        /// Inicio (fila, columna) 0-based.
        start: SelectionPoint,
        /// Fin (fila, columna) 0-based.
        end: SelectionPoint,
        /// Selección rectangular.
        block: bool,
    },
    /// Quitar la selección.
    ClearSelection,
    /// Copiar la selección actual al portapapeles.
    CopySelection,
    /// Devuelve el texto de la selección (semilla de la búsqueda).
    SelectionText(async_channel::Sender<Option<String>>),
    /// Devuelve el texto de la pantalla activa o de sus últimas líneas.
    ReadText {
        /// Últimas líneas con historial; `None` es la pantalla visible.
        lines: Option<usize>,
        /// Por donde se responde.
        reply: async_channel::Sender<String>,
    },
    /// Abre o cambia la búsqueda.
    Search(SearchQuery),
    /// Salta a la coincidencia siguiente o anterior.
    SearchStep(SearchDirection),
    /// Vuelve a contar las coincidencias (salida nueva).
    SearchRecount,
    /// Cierra la búsqueda.
    SearchClear,
    /// Foco entró o salió (DECSET 1004).
    Focus(bool),
    /// El PTY llegó a EOF (el proceso terminó o el canal se rompió).
    Eof,
    /// El proceso terminó con este estado.
    Exited(ExitInfo),
    /// Exporta el buffer actual; `None` si no hay nada que restaurar.
    Snapshot(async_channel::Sender<Option<TerminalSnapshot>>),
    /// Volcado puntual del grid para diagnóstico.
    Dump,
    /// Cierre ordenado del parser.
    Close,
}

/// Cambio de tamaño del grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizeRequest {
    /// Columnas visibles.
    pub cols: usize,
    /// Filas visibles.
    pub rows: usize,
    /// Ancho de celda en píxeles (para `CSI 14t`).
    pub cell_width: u16,
    /// Alto de celda en píxeles (para `CSI 14t`).
    pub cell_height: u16,
}

/// Asa de la vista sobre el hilo parser; nunca bloquea ni hace `join`.
pub struct ParserHandle {
    commands: async_channel::Sender<ParserCommand>,
    thread: Option<thread::JoinHandle<()>>,
}

/// Petición de instantánea en curso.
pub struct SnapshotRequest {
    receiver: async_channel::Receiver<Option<TerminalSnapshot>>,
}

impl SnapshotRequest {
    /// Espera la instantánea; `None` si el parser desapareció o no había nada
    /// que guardar.
    pub async fn wait(self) -> Option<TerminalSnapshot> {
        self.receiver.recv().await.ok().flatten()
    }
}

/// Petición del texto seleccionado en curso.
pub struct SelectionTextRequest {
    receiver: async_channel::Receiver<Option<String>>,
}

impl SelectionTextRequest {
    /// Espera el texto; `None` sin selección o si el parser desapareció.
    pub async fn wait(self) -> Option<String> {
        self.receiver.recv().await.ok().flatten()
    }
}

/// Petición del texto de la terminal en curso.
pub struct TextRequest {
    receiver: async_channel::Receiver<String>,
}

impl TextRequest {
    /// Espera el texto; `None` si el parser desapareció.
    pub async fn wait(self) -> Option<String> {
        self.receiver.recv().await.ok()
    }
}

impl std::fmt::Debug for TextRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TextRequest")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SelectionTextRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SelectionTextRequest")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SnapshotRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SnapshotRequest")
            .finish_non_exhaustive()
    }
}

impl ParserHandle {
    /// Pide una instantánea sin bloquear la UI. Devuelve `None` si el canal
    /// está saturado o el parser ya cerró; en ese caso se conserva la
    /// instantánea anterior, si existía.
    pub fn snapshot(&self) -> Option<SnapshotRequest> {
        let (sender, receiver) = async_channel::bounded(1);
        self.commands
            .try_send(ParserCommand::Snapshot(sender))
            .ok()?;
        Some(SnapshotRequest { receiver })
    }
    /// Pide un resize al parser. Devuelve `false` si la cola está llena y hay
    /// que reintentar en el siguiente frame (no bloquea la UI).
    pub fn resize(&self, request: ResizeRequest) -> bool {
        self.commands
            .try_send(ParserCommand::Resize(request))
            .is_ok()
    }

    /// Desplaza el viewport (`+` hacia el historial).
    pub fn scroll(&self, delta: i32) -> bool {
        self.commands.try_send(ParserCommand::Scroll(delta)).is_ok()
    }

    /// Vuelve al final del scrollback.
    pub fn scroll_to_bottom(&self) -> bool {
        self.commands
            .try_send(ParserCommand::ScrollToBottom)
            .is_ok()
    }

    /// Define la selección actual.
    pub fn select(&self, start: SelectionPoint, end: SelectionPoint, block: bool) -> bool {
        self.commands
            .try_send(ParserCommand::Select { start, end, block })
            .is_ok()
    }

    /// Quita la selección.
    pub fn clear_selection(&self) -> bool {
        self.commands
            .try_send(ParserCommand::ClearSelection)
            .is_ok()
    }

    /// Copia la selección; el texto llega como `TerminalEvent::Clipboard`.
    pub fn copy_selection(&self) -> bool {
        self.commands.try_send(ParserCommand::CopySelection).is_ok()
    }

    /// Pide el texto seleccionado sin pasar por el portapapeles.
    pub fn selection_text(&self) -> Option<SelectionTextRequest> {
        let (sender, receiver) = async_channel::bounded(1);
        self.commands
            .try_send(ParserCommand::SelectionText(sender))
            .ok()?;
        Some(SelectionTextRequest { receiver })
    }

    /// Pide el texto de la pantalla activa (`None`) o de sus últimas líneas.
    /// Devuelve `None` si la cola está llena o el parser cerró.
    pub fn read_text(&self, lines: Option<usize>) -> Option<TextRequest> {
        let (reply, receiver) = async_channel::bounded(1);
        self.commands
            .try_send(ParserCommand::ReadText { lines, reply })
            .ok()?;
        Some(TextRequest { receiver })
    }

    /// Abre o cambia la búsqueda.
    pub fn search(&self, query: SearchQuery) -> bool {
        self.commands.try_send(ParserCommand::Search(query)).is_ok()
    }

    /// Salta a la coincidencia siguiente o anterior.
    pub fn search_step(&self, direction: SearchDirection) -> bool {
        self.commands
            .try_send(ParserCommand::SearchStep(direction))
            .is_ok()
    }

    /// Pide un recuento de coincidencias.
    pub fn search_recount(&self) -> bool {
        self.commands.try_send(ParserCommand::SearchRecount).is_ok()
    }

    /// Cierra la búsqueda.
    pub fn search_clear(&self) -> bool {
        self.commands.try_send(ParserCommand::SearchClear).is_ok()
    }

    /// Informa al PTY del cambio de foco (solo si DECSET 1004 está activo).
    pub fn focus(&self, focused: bool) -> bool {
        self.commands
            .try_send(ParserCommand::Focus(focused))
            .is_ok()
    }

    /// Pide un volcado del grid si el diagnóstico está activo.
    pub fn dump(&self) {
        let _ = self.commands.try_send(ParserCommand::Dump);
    }

    /// Cierra el parser. No hace `join`: el hilo termina al vaciar el canal.
    pub fn close(&mut self) {
        let _ = self.commands.try_send(ParserCommand::Close);
        self.thread.take();
    }
}

impl std::fmt::Debug for ParserHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ParserHandle")
            .finish_non_exhaustive()
    }
}

/// Parámetros de arranque del parser.
#[derive(Debug)]
pub struct ParserSetup {
    /// Escritor compartido para respuestas al PTY.
    pub writer: PtyWriter,
    /// Paleta para `OSC 10/11/12`.
    pub palette: AnsiPalette,
    /// Tamaño inicial del grid.
    pub initial: GridSize,
    /// Ancho de celda en píxeles.
    pub cell_width: u16,
    /// Alto de celda en píxeles.
    pub cell_height: u16,
    /// Buffer previo que se reproduce antes de leer el PTY.
    pub restore: Option<TerminalSnapshot>,
    /// Líneas de historial pedidas por la configuración.
    pub scrollback: usize,
    /// Imágenes en línea (Sixel y kitty graphics).
    pub graphics: GraphicsConfig,
}

/// Arranca el hilo parser. `commands` es el emisor que conserva el asa;
/// `inbox` su receptor y `frames` el canal hacia la UI.
pub fn spawn_parser(
    commands: async_channel::Sender<ParserCommand>,
    inbox: async_channel::Receiver<ParserCommand>,
    frames: async_channel::Sender<ScreenFrame>,
    setup: ParserSetup,
) -> Result<ParserHandle, TerminalError> {
    let handle = thread::Builder::new()
        .name("axf-terminal-parser".into())
        .spawn(move || {
            let mut core = TerminalCore::new(setup);
            let mut force_full = true;

            // Diagnóstico opcional: no altera el render normal.
            let mut trace = Trace::from_env();

            'outer: while let Ok(first) = inbox.recv_blocking() {
                let mut batch = vec![first];
                let mut bytes_budget = 0usize;
                while bytes_budget < BATCH_LIMIT {
                    match inbox.try_recv() {
                        Ok(command) => {
                            if let ParserCommand::Bytes(bytes) = &command {
                                bytes_budget += bytes.len();
                            }
                            batch.push(command);
                        }
                        Err(async_channel::TryRecvError::Empty) => break,
                        Err(async_channel::TryRecvError::Closed) => break 'outer,
                    }
                }

                let mut batch_bytes = 0usize;
                let mut close = false;
                for command in batch {
                    match command {
                        ParserCommand::Bytes(bytes) => {
                            batch_bytes += bytes.len();
                            trace.record_bytes(&bytes);
                            core.advance(&bytes);
                        }
                        ParserCommand::Resize(request) => {
                            core.resize(request);
                            force_full = true;
                        }
                        ParserCommand::Scroll(delta) => {
                            core.scroll(delta);
                            force_full = true;
                        }
                        ParserCommand::ScrollToBottom => {
                            core.scroll_to_bottom();
                            force_full = true;
                        }
                        ParserCommand::Select { start, end, block } => {
                            core.select(start, end, block);
                        }
                        ParserCommand::ClearSelection => core.clear_selection(),
                        ParserCommand::CopySelection => core.copy_selection(),
                        ParserCommand::SelectionText(reply) => {
                            let _ = reply.try_send(core.selection_text());
                        }
                        ParserCommand::ReadText { lines, reply } => {
                            let _ = reply.try_send(core.text(lines));
                        }
                        ParserCommand::Search(query) => {
                            core.search_set(&query);
                            force_full = true;
                        }
                        ParserCommand::SearchStep(direction) => {
                            core.search_step(direction);
                            force_full = true;
                        }
                        ParserCommand::SearchRecount => core.search_recount(),
                        ParserCommand::SearchClear => core.search_clear(),
                        ParserCommand::Focus(focused) => core.focus(focused),
                        ParserCommand::Eof => {
                            core.push_event(TerminalEvent::Exited(None));
                        }
                        ParserCommand::Exited(info) => {
                            core.push_event(TerminalEvent::Exited(Some(info)));
                        }
                        ParserCommand::Snapshot(reply) => {
                            let snapshot = core.snapshot();
                            let snapshot = (!snapshot.is_empty()).then_some(snapshot);
                            let _ = reply.try_send(snapshot);
                        }
                        ParserCommand::Dump => {
                            trace.dump(&core.term);
                        }
                        ParserCommand::Close => {
                            close = true;
                            break;
                        }
                    }
                }
                if close {
                    break;
                }

                let frame = core.frame(force_full, batch_bytes);
                force_full = false;
                if frames.send_blocking(frame).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| TerminalError::Thread(error.to_string()))?;

    Ok(ParserHandle {
        commands,
        thread: Some(handle),
    })
}
