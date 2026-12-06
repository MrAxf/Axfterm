//! `[containers]`: sección de contenedores del panel derecho.
//!
//! ```toml
//! [containers]
//! enabled = true
//! cli = "docker"
//! refresh_ms = 3000
//! show_stopped = true
//! logs_tail = 500
//! ```
//!
//! Este crate solo comprueba la forma; las llamadas al CLI viven en
//! `axf_containers`.

use serde::{Deserialize, Serialize};

/// Longitud máxima del ejecutable del CLI.
pub const MAX_CONTAINER_CLI_CHARS: usize = 256;

/// `[containers]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ContainersConfig {
    /// Sección activa: sin ella no se ejecuta ningún comando del CLI.
    pub enabled: bool,
    /// Ejecutable compatible con Docker (`docker`, `podman` o una ruta). En
    /// proyectos WSL se ejecuta dentro de la distro.
    pub cli: String,
    /// Cada cuánto se relee la lista mientras la sección está a la vista,
    /// en milisegundos (1000–60000).
    pub refresh_ms: u64,
    /// Mostrar también los contenedores detenidos.
    pub show_stopped: bool,
    /// Líneas previas que muestra «Ver logs» (0–100000).
    pub logs_tail: u32,
}

impl Default for ContainersConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            cli: "docker".into(),
            refresh_ms: 3000,
            show_stopped: true,
            logs_tail: 500,
        }
    }
}
