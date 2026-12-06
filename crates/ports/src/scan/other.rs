//! Plataformas sin lector propio todavía (Linux/macOS: `ss`/`lsof` más
//! adelante).

use crate::{Listener, PortsError};

/// Sockets TCP en escucha (aún no disponible fuera de Windows).
pub fn list() -> Result<Vec<Listener>, PortsError> {
    Err(PortsError::Unsupported)
}
