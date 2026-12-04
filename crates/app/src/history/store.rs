//! Instantáneas de terminal en disco.
//!
//! Un archivo por terminal, fuera de `session.json` para no acercarse a su
//! límite. El nombre incluye un `epoch` de la ejecución: si la sesión se
//! recupera desde cero, los archivos de la vida anterior no se restauran por
//! error en una pestaña nueva con un id reutilizado.
//!
//! Todas las operaciones hacen E/S: la app las llama fuera del hilo de UI,
//! salvo [`HistoryStore::open`], que corre al arrancar, antes de la ventana.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axf_core::{MAX_SNAPSHOT_BYTES, SnapshotError, TerminalSnapshot};
use axf_workspace::TerminalId;

const EPOCH_FILE: &str = "epoch";
const SNAPSHOT_SUFFIX: &str = ".snap";

/// Error al leer o escribir el historial.
#[derive(Debug, thiserror::Error)]
pub(crate) enum HistoryError {
    /// Error de E/S.
    #[error("historial: {0}")]
    Io(#[from] std::io::Error),
    /// Instantánea inválida.
    #[error("historial: {0}")]
    Snapshot(#[from] SnapshotError),
    /// Archivo por encima del tope.
    #[error("historial demasiado grande")]
    TooLarge,
}

impl HistoryError {
    /// `true` si el archivo no se podrá leer nunca y conviene borrarlo. Una
    /// versión futura se conserva por si otra build sabe entenderla.
    pub(crate) fn discardable(&self) -> bool {
        match self {
            Self::TooLarge => true,
            Self::Snapshot(error) => !matches!(error, SnapshotError::UnsupportedVersion(_)),
            Self::Io(_) => false,
        }
    }
}

/// Almacén de instantáneas de la ejecución actual.
#[derive(Clone, Debug)]
pub(crate) struct HistoryStore {
    dir: Option<PathBuf>,
    epoch: String,
}

impl HistoryStore {
    /// Prepara el directorio. Con `fresh_session` (no se restauró ninguna
    /// pestaña) se estrena un `epoch` para no heredar archivos antiguos.
    pub(crate) fn open(dir: PathBuf, fresh_session: bool) -> Self {
        if let Err(error) = std::fs::create_dir_all(&dir) {
            tracing::warn!("no se pudo crear {}: {error}", dir.display());
            return Self::disabled();
        }
        let existing = if fresh_session {
            None
        } else {
            read_epoch(&dir)
        };
        let epoch = match existing {
            Some(epoch) => epoch,
            None => {
                let epoch = new_epoch();
                if let Err(error) =
                    axf_config::write_atomic(&dir.join(EPOCH_FILE), epoch.as_bytes())
                {
                    tracing::warn!("no se pudo escribir el epoch del historial: {error}");
                    return Self::disabled();
                }
                epoch
            }
        };
        Self {
            dir: Some(dir),
            epoch,
        }
    }

    /// Almacén que no guarda nada (historial desactivado o sin disco).
    pub(crate) fn disabled() -> Self {
        Self {
            dir: None,
            epoch: String::new(),
        }
    }

    /// `true` si el almacén escribe en disco.
    pub(crate) fn is_enabled(&self) -> bool {
        self.dir.is_some()
    }

    /// Almacén explícito para tests.
    #[cfg(test)]
    fn at(dir: PathBuf, epoch: &str) -> Self {
        std::fs::create_dir_all(&dir).expect("crea el directorio de test");
        Self {
            dir: Some(dir),
            epoch: epoch.to_owned(),
        }
    }

    /// Carga la instantánea de una terminal, si existe.
    pub(crate) fn load(
        &self,
        terminal: TerminalId,
    ) -> Result<Option<TerminalSnapshot>, HistoryError> {
        let Some(dir) = &self.dir else {
            return Ok(None);
        };
        let path = self.path(dir, terminal);
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let max = u64::try_from(MAX_SNAPSHOT_BYTES.saturating_add(4096)).unwrap_or(u64::MAX);
        if metadata.len() > max {
            return Err(HistoryError::TooLarge);
        }
        let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
        File::open(&path)?.take(max).read_to_end(&mut bytes)?;
        Ok(Some(TerminalSnapshot::decode(&bytes)?))
    }

    /// Carga y, si el archivo es irrecuperable, lo borra. Nunca falla.
    pub(crate) fn load_or_discard(&self, terminal: TerminalId) -> Option<TerminalSnapshot> {
        match self.load(terminal) {
            Ok(snapshot) => snapshot.filter(|snapshot| !snapshot.is_empty()),
            Err(error) => {
                tracing::warn!(%terminal, "no se pudo leer el historial: {error}");
                if error.discardable() {
                    self.remove(terminal);
                }
                None
            }
        }
    }

    /// Guarda una instantánea; si está vacía, retira la anterior.
    pub(crate) fn save(
        &self,
        terminal: TerminalId,
        snapshot: &TerminalSnapshot,
    ) -> Result<(), HistoryError> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        if snapshot.is_empty() {
            self.remove(terminal);
            return Ok(());
        }
        axf_config::write_atomic(&self.path(dir, terminal), &snapshot.encode())?;
        Ok(())
    }

    /// Elimina la instantánea de una terminal cerrada.
    pub(crate) fn remove(&self, terminal: TerminalId) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_file(self.path(dir, terminal));
        }
    }

    /// Borra archivos de pestañas que ya no existen y de ejecuciones
    /// anteriores. `keep` son todas las terminales de la sesión, estén o no
    /// arrancadas: una pestaña sin visitar conserva su historial.
    pub(crate) fn prune(&self, keep: &HashSet<TerminalId>) {
        let Some(dir) = &self.dir else {
            return;
        };
        let prefix = format!("{}-", self.epoch);
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!("no se pudo leer {}: {error}", dir.display());
                return;
            }
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(SNAPSHOT_SUFFIX) {
                continue;
            }
            let keep_file = name
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(SNAPSHOT_SUFFIX))
                .and_then(|raw| raw.parse::<u64>().ok())
                .is_some_and(|id| keep.contains(&TerminalId::new(id)));
            if !keep_file {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn path(&self, dir: &Path, terminal: TerminalId) -> PathBuf {
        dir.join(format!(
            "{}-{}{}",
            self.epoch,
            terminal.get(),
            SNAPSHOT_SUFFIX
        ))
    }
}

fn read_epoch(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(EPOCH_FILE)).ok()?;
    let epoch = text.trim();
    let valid = !epoch.is_empty()
        && epoch.len() <= 32
        && epoch
            .chars()
            .all(|character| character.is_ascii_alphanumeric());
    valid.then(|| epoch.to_owned())
}

fn new_epoch() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("{:x}{:x}", nanos, std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_core::EngineBench;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "axf-history-{name}-{}-{}",
            std::process::id(),
            new_epoch()
        ))
    }

    fn snapshot(text: &str) -> TerminalSnapshot {
        let mut engine = EngineBench::new(20, 4, 8, 16);
        engine.advance(text.as_bytes());
        engine.snapshot()
    }

    #[test]
    fn saves_loads_and_removes() {
        let dir = temp_dir("roundtrip");
        let store = HistoryStore::at(dir.clone(), "e1");
        let terminal = TerminalId::new(3);
        store.save(terminal, &snapshot("hola")).expect("guarda");
        let loaded = store.load_or_discard(terminal).expect("carga");
        assert_eq!(loaded.lines_text(), vec!["hola"]);
        store.remove(terminal);
        assert!(store.load_or_discard(terminal).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_epoch_does_not_see_old_files_and_prune_cleans_them() {
        let dir = temp_dir("epoch");
        let old = HistoryStore::at(dir.clone(), "viejo");
        old.save(TerminalId::new(1), &snapshot("antes"))
            .expect("guarda");
        let current = HistoryStore::at(dir.clone(), "nuevo");
        assert!(current.load_or_discard(TerminalId::new(1)).is_none());
        current
            .save(TerminalId::new(2), &snapshot("ahora"))
            .expect("guarda");
        current
            .save(TerminalId::new(3), &snapshot("cerrada"))
            .expect("guarda");
        current.prune(&HashSet::from([TerminalId::new(2)]));
        let names: Vec<String> = std::fs::read_dir(&dir)
            .expect("lee")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(SNAPSHOT_SUFFIX))
            .collect();
        assert_eq!(names, vec!["nuevo-2.snap".to_owned()]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_files_are_discarded() {
        let dir = temp_dir("corrupt");
        let store = HistoryStore::at(dir.clone(), "e1");
        let path = store.path(&dir, TerminalId::new(5));
        std::fs::write(&path, b"basura").expect("escribe");
        assert!(store.load_or_discard(TerminalId::new(5)).is_none());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn open_reuses_the_epoch_unless_the_session_is_fresh() {
        let dir = temp_dir("open");
        let first = HistoryStore::open(dir.clone(), true);
        let again = HistoryStore::open(dir.clone(), false);
        assert_eq!(first.epoch, again.epoch);
        let fresh = HistoryStore::open(dir.clone(), true);
        assert_ne!(first.epoch, fresh.epoch);
        let _ = std::fs::remove_dir_all(dir);
    }
}
