//! Vigilancia de un proyecto local: qué carpetas cambiaron.
//!
//! `notify` observa la raíz de forma recursiva; un hilo agrupa los eventos con
//! debounce y entrega por un canal acotado el conjunto de carpetas relativas
//! cuyo contenido cambió. El receptor recarga solo las que tiene cargadas.
//! Los proyectos WSL no se vigilan (sus rutas no son locales).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Silencio que cierra una ráfaga de eventos.
pub const DEBOUNCE: Duration = Duration::from_millis(200);
/// Tope de carpetas por ráfaga; por encima se pide recargar todo.
const MAX_DIRS_PER_BURST: usize = 256;

/// Carpetas que cambiaron en una ráfaga (rutas relativas con `/`; `""` es la
/// raíz). `everything` pide recargar todo lo cargado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirChanges {
    /// Carpetas cuyo listado cambió.
    pub dirs: BTreeSet<String>,
    /// Demasiados cambios: recargar todo.
    pub everything: bool,
}

/// No se pudo vigilar el proyecto.
#[derive(Debug, thiserror::Error)]
#[error("no se pudo vigilar «{path}»: {message}")]
pub struct WatchError {
    /// Carpeta.
    pub path: String,
    /// Detalle.
    pub message: String,
}

/// Watcher vivo: se deja de vigilar al soltarlo.
pub struct DirWatcher {
    /// Ráfagas de cambios.
    pub changes: Receiver<DirChanges>,
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for DirWatcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("DirWatcher").finish_non_exhaustive()
    }
}

/// Vigila `root` (carpeta local) de forma recursiva.
pub fn watch(root: &Path) -> Result<DirWatcher, WatchError> {
    let error = |message: String| WatchError {
        path: root.display().to_string(),
        message,
    };
    let base = root.to_path_buf();
    let (raw_tx, raw_rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let Ok(event) = result else {
            return;
        };
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        for path in event.paths {
            let _ = raw_tx.send(path);
        }
    })
    .map_err(|e| error(e.to_string()))?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| error(e.to_string()))?;

    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("axf-files-watch".into())
        .spawn(move || debounce_loop(&base, raw_rx, tx))
        .map_err(|e| error(format!("no se pudo crear el hilo: {e}")))?;
    Ok(DirWatcher {
        changes: rx,
        _watcher: watcher,
    })
}

fn debounce_loop(root: &Path, raw: mpsc::Receiver<PathBuf>, tx: Sender<DirChanges>) {
    loop {
        let Ok(first) = raw.recv() else {
            return;
        };
        let mut changes = DirChanges::default();
        add(&mut changes, root, &first);
        loop {
            match raw.recv_timeout(DEBOUNCE) {
                Ok(path) => add(&mut changes, root, &path),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if changes.dirs.is_empty() && !changes.everything {
            continue;
        }
        // Si el receptor aún no consumió la ráfaga anterior, las carpetas de
        // esta se perderían: se pide entonces una recarga completa.
        match tx.try_send(changes) {
            Ok(()) => {}
            Err(async_channel::TrySendError::Full(_)) => {
                let everything = DirChanges {
                    dirs: BTreeSet::new(),
                    everything: true,
                };
                if tx.send_blocking(everything).is_err() {
                    return;
                }
            }
            Err(async_channel::TrySendError::Closed(_)) => return,
        }
    }
}

/// Anota la carpeta padre del `path` cambiado. Lo que pasa dentro de `.git`
/// no cambia el árbol visible.
fn add(changes: &mut DirChanges, root: &Path, path: &Path) {
    if changes.everything {
        return;
    }
    let Some(rel) = relative_dir(root, path) else {
        return;
    };
    changes.dirs.insert(rel);
    if changes.dirs.len() > MAX_DIRS_PER_BURST {
        changes.dirs.clear();
        changes.everything = true;
    }
}

fn relative_dir(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.first().is_some_and(|first| first == ".git") {
        return None;
    }
    let parent = parts.len().saturating_sub(1);
    Some(parts[..parent].join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_paths_map_to_their_parent_directory() {
        let root = Path::new("proyecto");
        assert_eq!(
            relative_dir(root, &root.join("src").join("main.rs")).as_deref(),
            Some("src")
        );
        assert_eq!(
            relative_dir(root, &root.join("README.md")).as_deref(),
            Some("")
        );
        assert_eq!(relative_dir(root, &root.join(".git").join("index")), None);
        assert_eq!(relative_dir(root, Path::new("otro/archivo")), None);
    }

    #[test]
    fn large_bursts_become_a_full_reload() {
        let root = Path::new("p");
        let mut changes = DirChanges::default();
        for index in 0..=MAX_DIRS_PER_BURST {
            add(
                &mut changes,
                root,
                &root.join(format!("d{index}")).join("f"),
            );
        }
        assert!(changes.everything);
        assert!(changes.dirs.is_empty());
    }

    #[test]
    fn watcher_reports_a_new_file() {
        let dir = std::env::temp_dir().join(format!("axf_files_watch_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).expect("crea");
        let watcher = watch(&dir).expect("vigila");
        std::fs::write(dir.join("src").join("nuevo.rs"), "").expect("escribe");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut seen = false;
        while std::time::Instant::now() < deadline {
            match watcher.changes.try_recv() {
                Ok(changes) => {
                    if changes.everything || changes.dirs.contains("src") {
                        seen = true;
                        break;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(seen, "no llegó el cambio de src");
    }
}
