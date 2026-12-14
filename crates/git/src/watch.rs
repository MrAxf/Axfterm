//! Vigilancia de un repo local: avisa cuando el estado puede haber cambiado.
//!
//! `notify` observa la raíz del árbol de trabajo (y la carpeta de git si
//! está fuera, como en un worktree enlazado). Cuentan los cambios en
//! `index`, `HEAD`, `refs/`… y en archivos no ignorados por el `.gitignore`
//! de la raíz; los objetos, los logs, los `.lock` y las carpetas ignoradas
//! (`target/`, `node_modules/`) no despiertan a nadie. Un hilo agrupa los
//! eventos con debounce y entrega un aviso por un canal acotado. Los repos
//! WSL no se vigilan: se sondean.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Silencio que cierra una ráfaga de eventos.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// Entradas de la carpeta de git que cambian el estado visible.
const GIT_DIR_FILES: &[&str] = &[
    "index",
    "HEAD",
    "MERGE_HEAD",
    "REBASE_HEAD",
    "CHERRY_PICK_HEAD",
    "packed-refs",
    "FETCH_HEAD",
];

/// No se pudo vigilar el repo.
#[derive(Debug, thiserror::Error)]
#[error("no se pudo vigilar «{path}»: {message}")]
pub struct WatchError {
    /// Carpeta.
    pub path: String,
    /// Detalle.
    pub message: String,
}

/// Watcher vivo: se deja de vigilar al soltarlo.
pub struct GitWatcher {
    /// Un aviso por ráfaga de cambios relevantes.
    pub changes: Receiver<()>,
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for GitWatcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("GitWatcher").finish_non_exhaustive()
    }
}

/// Qué cambios cuentan.
struct Filter {
    top: PathBuf,
    git_dir: PathBuf,
    ignore: Gitignore,
}

impl Filter {
    fn new(top: &Path, git_dir: &Path) -> Self {
        let mut builder = GitignoreBuilder::new(top);
        // Si faltan o no se pueden leer, no se ignora nada más.
        let _ = builder.add(top.join(".gitignore"));
        let _ = builder.add(git_dir.join("info").join("exclude"));
        Self {
            top: top.to_path_buf(),
            git_dir: git_dir.to_path_buf(),
            ignore: builder.build().unwrap_or_else(|_| Gitignore::empty()),
        }
    }

    fn relevant(&self, path: &Path) -> bool {
        if let Ok(rel) = path.strip_prefix(&self.git_dir) {
            return git_dir_relevant(rel);
        }
        let Ok(rel) = path.strip_prefix(&self.top) else {
            return false;
        };
        let mut components = rel.components();
        match components.next() {
            None => return false,
            // Otra carpeta `.git` (submódulos) o la propia si no coincide
            // con `git_dir` por mayúsculas o enlaces.
            Some(first) if first.as_os_str() == ".git" => {
                return git_dir_relevant(components.as_path());
            }
            Some(_) => {}
        }
        let is_dir = path.is_dir();
        !self
            .ignore
            .matched_path_or_any_parents(rel, is_dir)
            .is_ignore()
    }
}

/// `true` si un cambio dentro de la carpeta de git afecta al estado.
fn git_dir_relevant(rel: &Path) -> bool {
    let text = rel.to_string_lossy().replace('\\', "/");
    if text.ends_with(".lock") {
        return false;
    }
    GIT_DIR_FILES.contains(&text.as_str()) || text.starts_with("refs/")
}

/// Vigila el árbol `top` y la carpeta de git `git_dir` (locales).
pub fn watch(top: &Path, git_dir: &Path) -> Result<GitWatcher, WatchError> {
    let error = |message: String| WatchError {
        path: top.display().to_string(),
        message,
    };
    let filter = Filter::new(top, git_dir);
    let (raw_tx, raw_rx) = mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let Ok(event) = result else {
            return;
        };
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        if event.paths.iter().any(|path| filter.relevant(path)) {
            let _ = raw_tx.send(());
        }
    })
    .map_err(|e| error(e.to_string()))?;
    watcher
        .watch(top, RecursiveMode::Recursive)
        .map_err(|e| error(e.to_string()))?;
    if !git_dir.starts_with(top) {
        watcher
            .watch(git_dir, RecursiveMode::Recursive)
            .map_err(|e| error(e.to_string()))?;
    }

    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("axf-git-watch".into())
        .spawn(move || debounce_loop(raw_rx, tx))
        .map_err(|e| error(format!("no se pudo crear el hilo: {e}")))?;
    Ok(GitWatcher {
        changes: rx,
        _watcher: watcher,
    })
}

fn debounce_loop(raw: mpsc::Receiver<()>, tx: Sender<()>) {
    loop {
        if raw.recv().is_err() {
            return;
        }
        loop {
            match raw.recv_timeout(DEBOUNCE) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        // Un aviso pendiente ya cubre este: si el canal está lleno, nada.
        if let Err(async_channel::TrySendError::Closed(())) = tx.try_send(()) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_dir_changes_that_matter() {
        assert!(git_dir_relevant(Path::new("index")));
        assert!(git_dir_relevant(Path::new("HEAD")));
        assert!(git_dir_relevant(Path::new("refs/heads/main")));
        assert!(!git_dir_relevant(Path::new("index.lock")));
        assert!(!git_dir_relevant(Path::new("refs/heads/main.lock")));
        assert!(!git_dir_relevant(Path::new("objects/ab/cdef")));
        assert!(!git_dir_relevant(Path::new("logs/HEAD")));
    }

    #[test]
    fn worktree_changes_respect_root_gitignore() {
        let dir = std::env::temp_dir().join(format!("axf-git-watch-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join(".gitignore"), "target/\n*.log\n").ok();
        let filter = Filter::new(&dir, &dir.join(".git"));
        assert!(filter.relevant(&dir.join("src").join("main.rs")));
        assert!(!filter.relevant(&dir.join("target").join("debug").join("x.o")));
        assert!(!filter.relevant(&dir.join("build.log")));
        assert!(filter.relevant(&dir.join(".git").join("index")));
        assert!(!filter.relevant(&dir.join(".git").join("objects").join("ab")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
