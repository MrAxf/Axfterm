//! PTY y proceso del programa del perfil. En Windows usa ConPTY a través de
//! `portable-pty`.
//!
//! La sesión expone `spawn`, `write`, `resize`, `kill` y `wait`. El proceso se
//! espera en un hilo propio para no bloquear nunca el hilo de UI; el código de
//! salida se publica como comando del parser y llega a la vista como evento.
//!
//! - [`spawn`]: `SpawnSpec`, `PtySizeSpec` y `TerminalSession`.
//! - [`io`]: escritor compartido e hilos lector y de espera.
//! - [`kill`]: cierre del árbol de procesos por plataforma.

mod io;
mod kill;
mod spawn;

pub use io::{ExitInfo, PtyWriter};
pub use spawn::{PtySizeSpec, SpawnSpec, TerminalSession};

/// Alias histórico de [`TerminalSession`].
pub type PtySession = TerminalSession;
