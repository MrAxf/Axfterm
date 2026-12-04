//! Sesiones reanudables leídas de los ficheros locales de cada CLI.
//!
//! Claude Code y Codex no informan del id de su sesión por la terminal, pero
//! lo dejan escrito en disco junto con el directorio de trabajo. Para reabrir
//! un agente en la misma sesión se busca el fichero de ese directorio que el
//! proceso empezó a escribir después de arrancar.
//!
//! Solo lectura local, sin red. Hace I/O: la app lo llama fuera del hilo de
//! UI. Añadir un agente es sumar una fila a [`LOCATORS`].

mod claude;
mod codex;

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::AgentKind;

/// Holgura al comparar el arranque del proceso (resolución de segundos) con
/// las fechas de los ficheros.
const START_SLACK: Duration = Duration::from_secs(5);

/// Directorios base donde los CLIs guardan sus sesiones. Explícitos para que
/// los tests no dependan del entorno.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionRoots {
    /// Carpeta personal (`%USERPROFILE%`, `$HOME` o el home de una distro WSL
    /// visto desde Windows).
    pub home: Option<PathBuf>,
    /// `CLAUDE_CONFIG_DIR`, si está definido.
    pub claude_dir: Option<PathBuf>,
    /// `CODEX_HOME`, si está definido.
    pub codex_home: Option<PathBuf>,
}

impl SessionRoots {
    /// Rutas del entorno del proceso.
    pub fn from_env() -> Self {
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        Self {
            home: var(home_var),
            claude_dir: var("CLAUDE_CONFIG_DIR"),
            codex_home: var("CODEX_HOME"),
        }
    }

    /// Rutas bajo un home concreto, sin variables de entorno (WSL).
    pub fn for_home(home: impl Into<PathBuf>) -> Self {
        Self {
            home: Some(home.into()),
            claude_dir: None,
            codex_home: None,
        }
    }
}

/// Un proceso de agente cuya sesión se busca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionLookup {
    /// Clave del llamante para reconocer el resultado.
    pub key: u64,
    /// Arranque del proceso.
    pub started: SystemTime,
}

/// Fichero de sesión candidato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionFile {
    /// Id reanudable.
    pub(crate) id: String,
    /// Creación del fichero (o última escritura si el sistema no la conoce).
    pub(crate) created: SystemTime,
    /// Última escritura.
    pub(crate) modified: SystemTime,
}

/// Lista las sesiones de `cwd` escritas desde `since`.
type Locator = fn(&SessionRoots, &str, SystemTime) -> Vec<SessionFile>;

/// Localizadores por id de agente.
const LOCATORS: &[(&str, Locator)] = &[("claude-code", claude::list), ("codex", codex::list)];

/// `true` si el agente deja sus sesiones en ficheros que se saben leer.
pub fn has_session_files(kind: &AgentKind) -> bool {
    LOCATORS.iter().any(|(id, _)| *id == kind.as_str())
}

/// Sesión de cada proceso del agente que corre en `cwd`.
///
/// Si hay varios procesos del mismo agente en el mismo directorio, cada uno
/// se queda con un fichero distinto: el que arrancó más tarde elige primero
/// el primer fichero creado tras su arranque. Devuelve `(clave, id)` solo de
/// los procesos con sesión.
pub fn find_sessions(
    kind: &AgentKind,
    roots: &SessionRoots,
    cwd: &str,
    lookups: &[SessionLookup],
) -> Vec<(u64, String)> {
    let Some((_, locator)) = LOCATORS.iter().find(|(id, _)| *id == kind.as_str()) else {
        return Vec::new();
    };
    let Some(since) = lookups.iter().map(|lookup| lookup.started).min() else {
        return Vec::new();
    };
    let since = since.checked_sub(START_SLACK).unwrap_or(since);
    assign(lookups, locator(roots, cwd, since))
}

/// Reparto puro de ficheros entre procesos.
pub(crate) fn assign(lookups: &[SessionLookup], files: Vec<SessionFile>) -> Vec<(u64, String)> {
    let mut order: Vec<&SessionLookup> = lookups.iter().collect();
    order.sort_by_key(|lookup| std::cmp::Reverse(lookup.started));
    let mut free = files;
    let mut found = Vec::new();
    for lookup in order {
        let since = lookup
            .started
            .checked_sub(START_SLACK)
            .unwrap_or(lookup.started);
        // Preferencia: el primer fichero creado tras el arranque; si no hay
        // (sesión reanudada que sigue escribiendo en su fichero), el que se
        // escribió más recientemente mientras el proceso vivía.
        let created_after = free
            .iter()
            .enumerate()
            .filter(|(_, file)| file.created >= since)
            .min_by_key(|(_, file)| file.created)
            .map(|(index, _)| index);
        let index = created_after.or_else(|| {
            free.iter()
                .enumerate()
                .filter(|(_, file)| file.modified >= since)
                .max_by_key(|(_, file)| file.modified)
                .map(|(index, _)| index)
        });
        if let Some(index) = index {
            let file = free.swap_remove(index);
            found.push((lookup.key, file.id));
        }
    }
    found
}

/// Creación y última escritura de un fichero.
pub(crate) fn file_times(metadata: &std::fs::Metadata) -> Option<(SystemTime, SystemTime)> {
    let modified = metadata.modified().ok()?;
    let created = metadata.created().unwrap_or(modified);
    Some((created, modified))
}

/// Compara rutas como las escribe cada sistema: sin separador final y, en
/// rutas de Windows, sin distinguir mayúsculas ni el tipo de barra.
pub(crate) fn same_path(left: &str, right: &str) -> bool {
    let normalize = |path: &str| {
        let windows = path.contains('\\') || path.as_bytes().get(1) == Some(&b':');
        let trimmed = path.trim().trim_end_matches(['\\', '/']);
        if windows {
            trimmed.replace('/', "\\").to_lowercase()
        } else {
            trimmed.to_owned()
        }
    };
    normalize(left) == normalize(right)
}

#[cfg(test)]
mod tests;
