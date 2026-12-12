//! Resolución de rutas de enlaces: candidatas (puro) y existencia (disco).
//!
//! Una ruta relativa se prueba primero contra el cwd de la pestaña (`OSC 7`) y
//! después contra la raíz del proyecto. En proyectos WSL las rutas POSIX se
//! traducen a `\\wsl.localhost\<distro>\…`. La comprobación en disco
//! (`check`) se hace fuera del hilo de UI y se recuerda poco tiempo en
//! [`LinkCache`].

use axf_core::wsl_unc;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Cuánto vale una comprobación de existencia.
const CACHE_TTL: Duration = Duration::from_secs(5);
/// Entradas a partir de las que se purgan las caducadas.
const CACHE_PRUNE_AT: usize = 1024;

/// Dónde se resuelven las rutas relativas de una terminal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkContext {
    /// Raíz del proyecto: nativa en local, POSIX en WSL.
    pub root: Option<PathBuf>,
    /// Distro de un proyecto WSL.
    pub wsl_distro: Option<String>,
}

/// Ruta que existe en disco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub(crate) path: PathBuf,
    pub(crate) is_dir: bool,
}

/// Rutas nativas que pueden corresponder a `raw`, por orden de preferencia.
pub(crate) fn candidates(
    raw: &str,
    cwd: Option<&Path>,
    context: &LinkContext,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    if raw.is_empty() {
        return Vec::new();
    }
    if is_windows_absolute(raw) || raw.starts_with(r"\\") {
        return vec![PathBuf::from(raw)];
    }

    let mut bases = Vec::new();
    match &context.wsl_distro {
        Some(distro) => {
            if raw.starts_with('/') {
                return vec![wsl_unc(distro, raw)];
            }
            if raw.starts_with('~') {
                // El home de la distro no se conoce sin preguntar a WSL.
                return Vec::new();
            }
            bases.extend(cwd.map(|cwd| wsl_base(distro, cwd)));
            bases.extend(
                context
                    .root
                    .as_ref()
                    .map(|root| wsl_unc(distro, &root.to_string_lossy())),
            );
        }
        None => {
            if raw.starts_with('/') {
                return unix_absolute(raw).into_iter().collect();
            }
            if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix(r"~\")) {
                return home
                    .map(|home| home.join(native(rest)))
                    .into_iter()
                    .collect();
            }
            bases.extend(cwd.map(Path::to_path_buf));
            bases.extend(context.root.clone());
        }
    }
    bases.dedup();

    let mut found = Vec::new();
    // `git diff` antepone `a/` y `b/` a las rutas del repositorio.
    let stripped = raw.strip_prefix("a/").or_else(|| raw.strip_prefix("b/"));
    for relative in std::iter::once(raw).chain(stripped) {
        for base in &bases {
            let candidate = base.join(native(relative));
            if !found.contains(&candidate) {
                found.push(candidate);
            }
        }
    }
    found
}

/// Primera candidata que existe. Toca el disco: solo fuera del hilo de UI.
pub(crate) fn check(candidates: &[PathBuf]) -> Option<Resolved> {
    candidates.iter().find_map(|path| {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Resolved {
            path: axf_core::paths::normalize(path),
            is_dir: metadata.is_dir(),
        })
    })
}

/// Clave de la caché: cwd de la terminal y ruta tal como aparece.
pub(crate) type CacheKey = (Option<PathBuf>, String);

/// Existencias comprobadas hace poco y comprobaciones en curso.
#[derive(Debug, Default)]
pub(crate) struct LinkCache {
    entries: HashMap<CacheKey, (Option<Resolved>, Instant)>,
    pending: HashSet<CacheKey>,
}

impl LinkCache {
    /// Resultado aún vigente para `key`: `Some(None)` = no existe.
    pub(crate) fn get(&self, key: &CacheKey, now: Instant) -> Option<Option<Resolved>> {
        self.entries
            .get(key)
            .filter(|(_, at)| now.saturating_duration_since(*at) < CACHE_TTL)
            .map(|(resolved, _)| resolved.clone())
    }

    /// Marca `key` como en comprobación; `false` si ya lo estaba.
    pub(crate) fn begin(&mut self, key: &CacheKey) -> bool {
        self.pending.insert(key.clone())
    }

    /// Guarda el resultado de una comprobación.
    pub(crate) fn finish(&mut self, key: CacheKey, resolved: Option<Resolved>, now: Instant) {
        self.pending.remove(&key);
        if self.entries.len() >= CACHE_PRUNE_AT {
            self.entries
                .retain(|_, (_, at)| now.saturating_duration_since(*at) < CACHE_TTL);
        }
        self.entries.insert(key, (resolved, now));
    }
}

fn is_windows_absolute(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Ruta absoluta Unix en un proyecto local. En Windows solo tienen sentido las
/// de MSYS/Git Bash (`/c/x` = `C:\x`).
fn unix_absolute(raw: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        let bytes = raw.as_bytes();
        let drive = *bytes.get(1)?;
        let after = bytes.get(2).copied();
        if drive.is_ascii_alphabetic() && matches!(after, None | Some(b'/')) {
            let rest = raw.get(3..).unwrap_or("");
            let drive = (drive as char).to_ascii_uppercase();
            return Some(PathBuf::from(format!(r"{drive}:\{}", native(rest))));
        }
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

/// Base nativa del cwd de una terminal WSL. `OSC 7` llega como
/// `file://<host>/home/u` y en Windows se convierte en `\\<host>\home\u`.
fn wsl_base(distro: &str, cwd: &Path) -> PathBuf {
    let text = cwd.to_string_lossy();
    let lower = text.to_ascii_lowercase();
    if lower.starts_with(r"\\wsl.localhost\") || lower.starts_with(r"\\wsl$\") {
        return cwd.to_path_buf();
    }
    if let Some(rest) = text.strip_prefix(r"\\") {
        let posix = rest.split_once('\\').map_or("", |(_host, path)| path);
        return wsl_unc(distro, &posix.replace('\\', "/"));
    }
    if text.starts_with('/') {
        return wsl_unc(distro, &text);
    }
    cwd.to_path_buf()
}

/// Separadores nativos para unir a una base.
fn native(relative: &str) -> String {
    if cfg!(windows) {
        relative.replace('/', r"\")
    } else {
        relative.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(root: &str) -> LinkContext {
        LinkContext {
            root: Some(PathBuf::from(root)),
            wsl_distro: None,
        }
    }

    #[test]
    #[cfg(windows)]
    fn relative_paths_try_cwd_then_root() {
        let found = candidates(
            "src/main.rs",
            Some(Path::new(r"C:\p\crates\a")),
            &local(r"C:\p"),
            None,
        );
        assert_eq!(
            found,
            [
                PathBuf::from(r"C:\p\crates\a\src\main.rs"),
                PathBuf::from(r"C:\p\src\main.rs"),
            ]
        );
    }

    #[test]
    #[cfg(windows)]
    fn absolute_and_msys_paths() {
        let context = local(r"C:\p");
        assert_eq!(
            candidates(r"D:\x\y.rs", None, &context, None),
            [PathBuf::from(r"D:\x\y.rs")]
        );
        assert_eq!(
            candidates("/c/Users/x.rs", None, &context, None),
            [PathBuf::from(r"C:\Users\x.rs")]
        );
        assert!(candidates("/usr/bin/env", None, &context, None).is_empty());
        assert_eq!(
            candidates("~/x.txt", None, &context, Some(Path::new(r"C:\Users\u"))),
            [PathBuf::from(r"C:\Users\u\x.txt")]
        );
    }

    #[test]
    #[cfg(windows)]
    fn git_diff_prefixes_are_also_tried() {
        let found = candidates("b/src/x.rs", None, &local(r"C:\p"), None);
        assert_eq!(
            found,
            [
                PathBuf::from(r"C:\p\b\src\x.rs"),
                PathBuf::from(r"C:\p\src\x.rs")
            ]
        );
    }

    #[test]
    #[cfg(windows)]
    fn wsl_paths_become_unc() {
        let context = LinkContext {
            root: Some(PathBuf::from("/home/u/p")),
            wsl_distro: Some("Ubuntu".into()),
        };
        assert_eq!(
            candidates("/etc/hosts", None, &context, None),
            [PathBuf::from(r"\\wsl.localhost\Ubuntu\etc\hosts")]
        );
        assert_eq!(
            candidates(
                "src/x.rs",
                Some(Path::new(r"\\host\home\u\p\sub")),
                &context,
                None
            ),
            [
                PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\p\sub\src\x.rs"),
                PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\p\src\x.rs"),
            ]
        );
    }

    #[test]
    fn cache_expires_and_tracks_pending() {
        let mut cache = LinkCache::default();
        let key: CacheKey = (None, "x".into());
        let now = Instant::now();
        assert!(cache.begin(&key));
        assert!(!cache.begin(&key));
        cache.finish(key.clone(), None, now);
        assert_eq!(cache.get(&key, now), Some(None));
        assert_eq!(cache.get(&key, now + CACHE_TTL), None);
        assert!(cache.begin(&key));
    }

    #[test]
    fn check_finds_existing_files_and_folders() {
        let dir = std::env::temp_dir();
        let resolved = check(&[dir.join("axf-no-existe-123"), dir.clone()]);
        assert!(resolved.is_some_and(|resolved| resolved.is_dir));
        assert_eq!(check(&[dir.join("axf-no-existe-123")]), None);
    }
}
