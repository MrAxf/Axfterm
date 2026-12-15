//! Puertos TCP en escucha de Axfterm, sin GPUI.
//!
//! - [`list`]: sockets en escucha del sistema con el pid que los posee.
//! - [`listener`]: agrupación IPv4/IPv6 por `(pid, puerto)` y URL.
//! - [`ownership`]: a qué pestaña cuelga un proceso por su ascendencia.
//! - [`system`]: procesos del sistema (ruido) y relés (WSL, Docker).
//! - [`kill_tree`]: cierra el proceso dueño y sus descendientes.
//! - [`wsl`]: puertos y cierre de procesos dentro de una distro WSL.
//!
//! Todo lo que consulta el sistema o lanza procesos bloquea: se llama desde
//! el executor de fondo, nunca desde el hilo de UI.

mod error;
mod kill;
pub mod listener;
pub mod ownership;
mod scan;
pub mod system;
pub mod wsl;

pub use error::PortsError;
pub use kill::kill_tree;
pub use listener::{Listener, PortEntry, group};
pub use scan::list;
