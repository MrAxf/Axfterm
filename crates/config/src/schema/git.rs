//! `[git]`: sección Git del panel derecho y decoraciones.
//!
//! ```toml
//! [git]
//! enabled = true
//! binary = "git"
//! pager = ""
//! explorer_decorations = true
//! sidebar_branch = true
//! conventional_commits = true
//! refresh_ms = 2000
//! ```
//!
//! Este crate solo comprueba la forma; las órdenes viven en `axf_git`.

use serde::{Deserialize, Serialize};

/// Tope de caracteres de `git.binary`.
pub const MAX_GIT_BINARY_CHARS: usize = 256;
/// Tope de caracteres de `git.pager`.
pub const MAX_GIT_PAGER_CHARS: usize = 256;

/// `[git]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GitConfig {
    /// Integración activa: sin ella no se ejecuta git.
    pub enabled: bool,
    /// Ejecutable: `git` o una ruta sin espacios (en WSL, dentro de la
    /// distro).
    pub binary: String,
    /// Paginador de los diffs en pestaña (`delta`, `diff-so-fancy`…);
    /// vacío, sin paginador.
    pub pager: String,
    /// Color y letra de estado en el explorador.
    pub explorer_decorations: bool,
    /// Rama en la fila del proyecto de la sidebar.
    pub sidebar_branch: bool,
    /// El commit se escribe paso a paso según Conventional Commits 1.0.0
    /// (tipo, ámbito, descripción, cuerpo, cambio incompatible y footers);
    /// desactivado, un campo de mensaje libre.
    pub conventional_commits: bool,
    /// Sondeo cuando no hay watcher (WSL) o como respaldo, en milisegundos
    /// (1000–60000).
    pub refresh_ms: u64,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            binary: "git".to_owned(),
            pager: String::new(),
            explorer_decorations: true,
            sidebar_branch: true,
            conventional_commits: true,
            refresh_ms: 2000,
        }
    }
}
