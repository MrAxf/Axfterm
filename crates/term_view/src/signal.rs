//! Señales que la terminal publica hacia la app (agentes, pestañas, título).

use axf_core::{ExitInfo, ProgramStatus};
use std::path::PathBuf;

/// Señal pendiente de una terminal; la app las retira con
/// `TerminalView::take_signals` y las traduce a estado de agentes y pestañas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalSignal {
    /// Reporte de estado de un programa (`OSC 7501`).
    ProgramStatus(ProgramStatus),
    /// Campana (`BEL`).
    Bell,
    /// Notificación de escritorio (`OSC 9/777/1337`), con su texto si lo hay.
    Notification(Option<String>),
    /// El título anunciado por la shell (`OSC 0/2`) cambió; `None` lo borra.
    TitleChanged(Option<String>),
    /// El directorio de trabajo anunciado (`OSC 7`) cambió.
    CwdChanged(PathBuf),
    /// Llegó salida del PTY. Se coalesce: como mucho una pendiente en la cola.
    Output,
    /// El proceso terminó; `None` si el PTY cerró sin código.
    Exited(Option<ExitInfo>),
}

/// Destino de un enlace ya resuelto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// URL web (`http(s)://`).
    Url(String),
    /// Archivo o carpeta que existe, con la posición que indicaba el texto.
    Path {
        /// Ruta nativa (en WSL, `\\wsl.localhost\…`).
        path: PathBuf,
        /// Línea (1-based), si el texto la llevaba.
        line: Option<u32>,
        /// Columna (1-based), si el texto la llevaba.
        column: Option<u32>,
        /// Es una carpeta.
        is_dir: bool,
    },
}

/// Petición de abrir un enlace: la app decide cómo (navegador, editor,
/// aplicación del sistema o explorador).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenLink {
    /// Qué abrir.
    pub target: LinkTarget,
    /// Revelar en el explorador en vez de abrir (`Ctrl+Mayús+clic`).
    pub reveal: bool,
}

/// Evento GPUI de `TerminalView`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalViewEvent {
    /// Hay señales nuevas en la cola (`take_signals`).
    SignalsPending,
    /// El usuario abrió un enlace (clic o modo pistas).
    OpenLink(OpenLink),
    /// El usuario pulsó el botón del aviso de fin de proceso.
    RestartRequested,
}
