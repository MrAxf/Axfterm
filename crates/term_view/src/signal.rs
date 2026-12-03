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

/// Evento GPUI de `TerminalView`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalViewEvent {
    /// Hay señales nuevas en la cola (`take_signals`).
    SignalsPending,
}
