//! `[ports]`: sección de puertos en escucha del panel derecho.
//!
//! ```toml
//! [ports]
//! enabled = true
//! refresh_ms = 3000
//! show_system = false
//! ```
//!
//! Este crate solo comprueba la forma; la lectura de sockets vive en
//! `axf_ports`.

use serde::{Deserialize, Serialize};

/// `[ports]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PortsConfig {
    /// Sección activa: sin ella no se consulta la tabla de sockets.
    pub enabled: bool,
    /// Cada cuánto se relee la lista mientras la sección está a la vista,
    /// en milisegundos (1000–60000).
    pub refresh_ms: u64,
    /// Mostrar también los puertos de procesos del sistema (`svchost`…)
    /// en la vista «todos».
    pub show_system: bool,
}

impl Default for PortsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            refresh_ms: 3000,
            show_system: false,
        }
    }
}
