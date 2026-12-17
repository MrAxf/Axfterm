//! Persistencia de la sesión (`session.json`).
//!
//! Formato versionado (`version`), escritura atómica y recuperación sin perder
//! el archivo original. Una versión futura se rechaza sin tocar el archivo; un
//! archivo dañado se aparta con un backup fechado y se arranca con un
//! workspace vacío. La sesión es de la app: no se recarga en caliente.
//!
//! Todas las funciones hacen E/S bloqueante: la app las llama fuera del hilo
//! de UI.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use axf_config::fs_util::{backup_file, read_bounded, write_atomic};
use serde::{Deserialize, Serialize};

use crate::ids::IdCounters;
use crate::layout::PaneTree;
use crate::pane::Pane;
use crate::project::Project;
use crate::tab::Tab;
use crate::workspace::{Focus, ProjectLayout};
use crate::{DockState, PaneId, ProjectId, TabId, WindowState, Workspace};

#[cfg(test)]
mod tests;

/// Versión del esquema de `session.json` que escribe esta build.
///
/// La 2 guarda un layout por proyecto. Se subió para que una build anterior
/// rechace el archivo en vez de perder las pestañas de los ocultos.
pub const SESSION_VERSION: u32 = 2;

/// Versión con un único layout compartido por todos los proyectos; se lee y
/// se reparte en [`Workspace::from_session`].
pub(crate) const SHARED_LAYOUT_VERSION: u32 = 1;

/// Tope de tamaño de `session.json`; por encima se trata como dañado.
pub const MAX_SESSION_BYTES: u64 = 4 * 1024 * 1024;

/// Contenido serializado de `session.json`.
///
/// Es una foto del [`Workspace`]; se obtiene con [`Workspace::to_session`] y
/// se restaura (saneada) con [`Workspace::from_session`]. Los mapas son
/// ordenados para que el archivo sea estable entre guardados.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceSession {
    /// Versión del esquema.
    pub version: u32,
    /// Proyectos en orden de sidebar.
    pub projects: Vec<Project>,
    /// Proyecto visible.
    #[serde(default)]
    pub current: Option<ProjectId>,
    /// Árbol de paneles del proyecto visible.
    pub layout: PaneTree,
    /// Layouts de los proyectos ocultos.
    #[serde(default)]
    pub parked: BTreeMap<ProjectId, ProjectLayout>,
    /// Paneles hoja de todos los layouts.
    pub panes: BTreeMap<PaneId, Pane>,
    /// Pestañas.
    pub tabs: BTreeMap<TabId, Tab>,
    /// Foco al guardar.
    pub focus: Focus,
    /// Proyectos plegados en la sidebar.
    #[serde(default)]
    pub collapsed: BTreeSet<ProjectId>,
    /// Orden de las terminales en la sidebar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sidebar_order: Vec<TabId>,
    /// Panel derecho y carpetas desplegadas del explorador.
    #[serde(default)]
    pub dock: DockState,
    /// Tamaño, posición y maximizado de la ventana al cerrarse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    /// Contadores de IDs, para no reutilizarlos tras restaurar.
    pub ids: IdCounters,
}

/// Error al leer o escribir la sesión.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// Error de E/S.
    #[error("sesión: {0}")]
    Io(#[from] std::io::Error),
    /// JSON inválido o con una estructura inesperada.
    #[error("sesión inválida: {0}")]
    Json(#[from] serde_json::Error),
    /// Falta el campo `version`.
    #[error("sesión sin campo version")]
    MissingVersion,
    /// Versión futura o desconocida.
    #[error("sesión con versión no soportada: {0}")]
    UnsupportedVersion(u64),
}

/// Resultado de [`load_or_recover`]: siempre hay un workspace utilizable.
#[derive(Clone, Debug)]
pub struct SessionLoad {
    /// Workspace restaurado, o vacío si no había sesión válida.
    pub workspace: Workspace,
    /// Aviso accionable para el usuario (backup o versión no soportada).
    pub warning: Option<String>,
    /// `true` si el archivo es de una versión futura: la app no debe
    /// sobrescribirlo para no degradarlo.
    pub preserve_file: bool,
}

/// Lee y valida `session.json`. `Ok(None)` si no existe.
pub fn load_session(path: &Path) -> Result<Option<WorkspaceSession>, SessionError> {
    let Some(text) = read_bounded(path, MAX_SESSION_BYTES)? else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_str(&text)?;
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .ok_or(SessionError::MissingVersion)?;
    let supported = u64::from(SHARED_LAYOUT_VERSION)..=u64::from(SESSION_VERSION);
    if !supported.contains(&version) {
        return Err(SessionError::UnsupportedVersion(version));
    }
    Ok(Some(serde_json::from_value(value)?))
}

/// Carga la sesión sin fallar nunca.
///
/// - Sin archivo: workspace vacío, sin aviso.
/// - Versión futura: workspace vacío, aviso y archivo intacto
///   (`preserve_file`).
/// - Archivo dañado (JSON, tamaño, E/S): se aparta como
///   `session.json.bak-YYYYMMDD-HHMMSS` y se arranca vacío con aviso.
pub fn load_or_recover(path: &Path) -> SessionLoad {
    let (workspace, warning, preserve_file) = match load_session(path) {
        Ok(Some(session)) => (Workspace::from_session(session), None, false),
        Ok(None) => (Workspace::new(), None, false),
        Err(SessionError::UnsupportedVersion(version)) if version > u64::from(SESSION_VERSION) => {
            let warning = format!(
                "session.json tiene versión {version} y esta build solo entiende \
                 {SESSION_VERSION}; se arranca con un workspace vacío sin modificar el archivo."
            );
            (Workspace::new(), Some(warning), true)
        }
        Err(error) => {
            let warning = match backup_file(path) {
                Ok(Some(backup)) => format!(
                    "session.json no se pudo leer ({error}). Copia conservada en {}.",
                    backup.display()
                ),
                Ok(None) => format!("session.json no se pudo leer ({error})."),
                Err(backup_error) => format!(
                    "session.json no se pudo leer ({error}) y la copia falló ({backup_error})."
                ),
            };
            (Workspace::new(), Some(warning), false)
        }
    };
    SessionLoad {
        workspace,
        warning,
        preserve_file,
    }
}

/// Guarda la sesión de forma atómica (temporal + rename).
pub fn save_session(path: &Path, session: &WorkspaceSession) -> Result<(), SessionError> {
    let mut json = serde_json::to_vec_pretty(session)?;
    json.push(b'\n');
    write_atomic(path, &json)?;
    Ok(())
}
