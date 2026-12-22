//! Dónde vive un proyecto y cómo se nombra cada archivo hacia fuera.
//!
//! Hacia la terminal, el portapapeles o el sistema, los archivos de un
//! proyecto WSL se expresan con su ruta Windows (`\\wsl.localhost\<distro>\…`):
//! [`axf_core::quote_path`] la convierte en POSIX para un shell WSL y la deja
//! UNC para PowerShell.

use crate::entry::Entry;
use crate::listing::{ListError, ListOptions, list_local, list_wsl};
use crate::search::{SearchResult, search_local, search_wsl};
use std::path::PathBuf;

/// Raíz de un proyecto.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProjectLocation {
    /// Carpeta de Windows (o del sistema anfitrión).
    Local(PathBuf),
    /// Carpeta POSIX dentro de una distro WSL; nunca se pasa a `std::fs`.
    Wsl {
        /// Distro registrada.
        distro: String,
        /// Ruta POSIX absoluta.
        root: String,
    },
}

impl ProjectLocation {
    /// Ruta nativa (Windows) de `rel`; la raíz si `rel` está vacía.
    pub fn native_path(&self, rel: &str) -> PathBuf {
        match self {
            Self::Local(root) => rel
                .split('/')
                .filter(|part| !part.is_empty())
                .fold(root.clone(), |path, part| path.join(part)),
            Self::Wsl { distro, root } => axf_core::wsl_unc(distro, &format!("{root}/{rel}")),
        }
    }

    /// Nombre de la carpeta raíz.
    pub fn root_name(&self) -> String {
        match self {
            Self::Local(root) => root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.display().to_string()),
            Self::Wsl { root, .. } => root
                .rsplit('/')
                .find(|part| !part.is_empty())
                .unwrap_or("/")
                .to_owned(),
        }
    }

    /// ¿Se puede vigilar con un watcher del sistema de archivos local?
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    /// Lista la carpeta relativa `rel`. Bloquea: llamar fuera del hilo de UI.
    pub fn list(&self, rel: &str, options: &ListOptions) -> Result<Vec<Entry>, ListError> {
        match self {
            Self::Local(_) => list_local(&self.native_path(rel), rel, options),
            Self::Wsl { distro, root } => {
                let dir = if rel.is_empty() {
                    root.clone()
                } else {
                    format!("{}/{rel}", root.trim_end_matches('/'))
                };
                list_wsl(distro, &dir, rel, options)
            }
        }
    }

    /// Busca por nombre en todo el proyecto. Bloquea: llamar fuera del hilo
    /// de UI.
    pub fn search(&self, query: &str, options: &ListOptions) -> Result<SearchResult, ListError> {
        match self {
            Self::Local(root) => search_local(root, query, options),
            Self::Wsl { distro, root } => search_wsl(distro, root, query, options),
        }
    }

    /// Ruta relativa de una ruta del proyecto (`None` si está fuera): nativa
    /// en proyectos locales (eventos del watcher, cwd de la terminal) y POSIX
    /// en WSL (cwd que informa la shell).
    pub fn relative(&self, path: &std::path::Path) -> Option<String> {
        let root = match self {
            Self::Local(root) => root,
            Self::Wsl { root, .. } => {
                let text = path.to_string_lossy().replace('\\', "/");
                let root = root.trim_end_matches('/');
                let rest = text.strip_prefix(root)?;
                if !(rest.is_empty() || rest.starts_with('/')) {
                    return None;
                }
                return Some(rest.trim_matches('/').to_owned());
            }
        };
        let rest = path.strip_prefix(root).ok()?;
        let parts: Vec<_> = rest
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        Some(parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_paths_become_unc() {
        let location = ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/juan/app".into(),
        };
        assert_eq!(
            location.native_path("deploy/docker-compose.yml"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\juan\app\deploy\docker-compose.yml")
        );
        assert_eq!(
            location.native_path(""),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\juan\app")
        );
        assert_eq!(location.root_name(), "app");
        assert_eq!(
            location
                .relative(std::path::Path::new("/home/juan/app/src/x"))
                .as_deref(),
            Some("src/x")
        );
        assert_eq!(
            location
                .relative(std::path::Path::new("/home/juan/app"))
                .as_deref(),
            Some("")
        );
        assert_eq!(
            location.relative(std::path::Path::new("/home/juan/apple")),
            None
        );
    }

    #[test]
    fn local_paths_join_components() {
        let root = PathBuf::from("proyecto");
        let location = ProjectLocation::Local(root.clone());
        assert_eq!(
            location.native_path("src/main.rs"),
            root.join("src").join("main.rs")
        );
        assert_eq!(location.root_name(), "proyecto");
        assert_eq!(
            location
                .relative(&root.join("src").join("main.rs"))
                .as_deref(),
            Some("src/main.rs")
        );
        assert_eq!(location.relative(&PathBuf::from("otro")), None);
    }
}
