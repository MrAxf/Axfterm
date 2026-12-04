//! Pestañas: terminal, perfil, títulos y último directorio conocido.
//!
//! El estado vivo de los agentes no vive aquí: es runtime-only y la app lo
//! guarda indexado por `TabId`. Lo único que se persiste es [`TabResume`]: qué
//! agente reabrir (y en qué sesión) y el texto que quedó sin enviar, para
//! restaurar la pestaña al reabrir la app.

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
    /// Qué hay que reabrir al restaurar la pestaña.
    #[serde(default, skip_serializing_if = "TabResume::is_empty")]
    pub resume: TabResume,
}

/// Lo que se reabre en una pestaña restaurada, además de su historial.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabResume {
    /// Agente que estaba abierto al cerrar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentResume>,
    /// Texto escrito y sin enviar (prompt del shell o caja del agente).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_input: Option<String>,
}

impl TabResume {
    /// `true` si no hay nada que reabrir.
    pub fn is_empty(&self) -> bool {
        self.agent.is_none() && self.pending_input.is_none()
    }
}

/// Agente a reanudar. `kind` es el id del registro de agentes; `workspace` no
/// conoce el registro, así que se guarda como texto.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentResume {
    /// Id del agente en el registro (`claude-code`, `codex`…).
    pub kind: String,
    /// Sesión concreta del agente, si se pudo averiguar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Directorio donde corría el agente (dialecto del host): la terminal
    /// restaurada arranca ahí para que el CLI encuentre su sesión.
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
            resume: TabResume::default(),
        }
    }
}
