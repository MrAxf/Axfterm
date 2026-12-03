//! Cuota de la suscripción de un agente, leída **solo de disco local**.
//!
//! Sin red: una fuente solo existe si el CLI deja su cuota escrita en sus
//! propios ficheros. Hoy solo Codex lo hace (`rate_limits` en los
//! `token_count` de sus sesiones). Añadir otra fuente es sumar una fila a
//! [`SOURCES`].
//!
//! La lectura hace I/O: la app la llama fuera del hilo de UI.

mod codex;

use std::path::PathBuf;
use std::time::SystemTime;

use crate::AgentKind;

/// Consumo de la ventana de cuota más restrictiva.
#[derive(Clone, Debug, PartialEq)]
pub struct Quota {
    /// Fracción usada, 0–1.
    pub used: f32,
    /// Duración de la ventana en minutos, si se conoce.
    pub window_minutes: Option<u64>,
    /// Momento en que la ventana se reinicia, si se conoce.
    pub resets_at: Option<SystemTime>,
}

/// Directorios base donde los CLIs guardan sus datos. Explícitos para que
/// los tests no dependan del entorno.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotaPaths {
    /// Carpeta personal (`%USERPROFILE%`, `$HOME`).
    pub home: Option<PathBuf>,
    /// `CODEX_HOME`, si está definido.
    pub codex_home: Option<PathBuf>,
}

impl QuotaPaths {
    /// Rutas del entorno del proceso.
    pub fn from_env() -> Self {
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        Self {
            home: std::env::var_os(home_var)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            codex_home: std::env::var_os("CODEX_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
        }
    }
}

type Reader = fn(&QuotaPaths, SystemTime) -> Option<Quota>;

/// Fuentes de cuota por id de agente.
const SOURCES: &[(&str, Reader)] = &[("codex", codex::read)];

/// `true` si el agente tiene una fuente de cuota local.
pub fn has_quota_source(kind: &AgentKind) -> bool {
    SOURCES.iter().any(|(id, _)| *id == kind.as_str())
}

/// Cuota vigente del agente. `None` si no hay fuente, no hay datos o la
/// ventana ya se reinició (el dato está caducado).
pub fn read_quota(kind: &AgentKind, paths: &QuotaPaths, now: SystemTime) -> Option<Quota> {
    let (_, reader) = SOURCES.iter().find(|(id, _)| *id == kind.as_str())?;
    reader(paths, now)
}
