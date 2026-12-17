//! `[control]`: manejar Axfterm desde sus terminales con el CLI `axf`.
//!
//! ```toml
//! [control]
//! enabled = true
//! ```

use serde::{Deserialize, Serialize};

/// `[control]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ControlConfig {
    /// Canal de control activo: sin él las terminales no reciben las
    /// variables `AXFTERM_*` y `axf` no funciona. Se lee al arrancar.
    pub enabled: bool,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}
