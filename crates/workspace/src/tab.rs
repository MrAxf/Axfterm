//! Pestañas: terminal, perfil, títulos y último directorio conocido.
//!
//! El estado de los agentes no vive aquí: es runtime-only y la app lo guarda
//! indexado por `TabId`.

use axf_config::ProfileId;
use serde::{Deserialize, Serialize};

use crate::{ProjectId, TerminalId};

/// Pestaña de un panel.
///
/// `project_id`, `terminal_id` y `profile_id` no cambian al mover la pestaña
/// entre paneles. `title` es el título visible; `auto_title` es el nombre del
/// perfil, que se restaura al quitar un nombre manual.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    /// Proyecto al que pertenece la pestaña.
    pub project_id: ProjectId,
    /// Terminal (PTY) ligada a la pestaña.
    pub terminal_id: TerminalId,
    /// Perfil con el que se arranca el PTY.
    pub profile_id: ProfileId,
    /// Título visible.
    pub title: String,
    /// Título automático (nombre del perfil).
    #[serde(default)]
    pub auto_title: String,
    /// Si el usuario renombró la pestaña; el título del shell ya no la pisa.
    #[serde(default)]
    pub custom_title: bool,
    /// Último directorio de trabajo conocido (OSC 7), en el dialecto del host
    /// del proyecto. Al restaurar, la terminal arranca ahí.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

impl Tab {
    /// Crea una pestaña con su perfil y título inicial.
    pub fn new(
        project_id: ProjectId,
        terminal_id: TerminalId,
        profile_id: ProfileId,
        title: impl Into<String>,
    ) -> Self {
        let title = title.into();
        Self {
            project_id,
            terminal_id,
            profile_id,
            title: title.clone(),
            auto_title: title,
            custom_title: false,
            cwd: None,
        }
    }
}
