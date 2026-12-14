//! Dónde está el repo respecto a la raíz del proyecto.

use std::path::PathBuf;
use std::time::Duration;

use axf_files::ProjectLocation;

use crate::Repo;
use crate::cli::{self, GitError};

/// Raíz del repo, carpeta del proyecto dentro de él y carpeta `.git`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RepoInfo {
    /// Raíz del árbol de trabajo (formato del sistema donde corre git).
    pub top: String,
    /// Carpeta del proyecto relativa a `top`, con `/` y sin barra final
    /// (`""` si el proyecto es la raíz del repo).
    pub prefix: String,
    /// Carpeta de git absoluta (`.git` o la del worktree enlazado).
    pub git_dir: String,
}

impl RepoInfo {
    /// Ruta relativa al repo → relativa al proyecto; `None` si cae fuera.
    pub fn project_rel<'a>(&self, path: &'a str) -> Option<&'a str> {
        if self.prefix.is_empty() {
            return Some(path);
        }
        if path == self.prefix {
            return Some("");
        }
        path.strip_prefix(self.prefix.as_str())?.strip_prefix('/')
    }

    /// Ruta relativa al repo vista desde la raíz del proyecto (con `../`
    /// si cae fuera). Para órdenes que no admiten pathspecs (`--no-index`).
    pub fn from_project(&self, path: &str) -> String {
        if let Some(rel) = self.project_rel(path) {
            return rel.to_owned();
        }
        let up = self
            .prefix
            .split('/')
            .filter(|part| !part.is_empty())
            .count();
        format!("{}{path}", "../".repeat(up))
    }

    /// Ruta nativa (local o UNC de WSL) de un archivo del repo.
    pub fn native_path(&self, repo: &Repo, path: &str) -> PathBuf {
        let location = match repo {
            Repo::Local { .. } => ProjectLocation::Local(PathBuf::from(&self.top)),
            Repo::Wsl { distro, .. } => ProjectLocation::Wsl {
                distro: distro.clone(),
                root: self.top.clone(),
            },
        };
        location.native_path(path)
    }
}

/// Lee la ubicación del repo con una sola llamada.
pub fn discover(repo: &Repo, timeout: Duration) -> Result<RepoInfo, GitError> {
    let text = cli::run_text(
        repo,
        &[
            "rev-parse",
            "--show-toplevel",
            "--show-prefix",
            "--absolute-git-dir",
        ],
        timeout,
    )?;
    parse(&text).ok_or(GitError::NotARepo)
}

/// Parsea las tres líneas de `rev-parse` (el prefijo puede ser una línea
/// vacía).
pub fn parse(text: &str) -> Option<RepoInfo> {
    let mut lines = text.lines().map(|line| line.trim_end_matches('\r'));
    let top = lines.next()?.trim().to_owned();
    let prefix = lines.next()?.trim().trim_end_matches('/').to_owned();
    let git_dir = lines.next()?.trim().to_owned();
    if top.is_empty() || git_dir.is_empty() {
        return None;
    }
    Some(RepoInfo {
        top,
        prefix,
        git_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_root_and_subfolder() {
        let root = parse("C:/Proyectos/axfterm\n\nC:/Proyectos/axfterm/.git\n");
        assert_eq!(
            root,
            Some(RepoInfo {
                top: "C:/Proyectos/axfterm".into(),
                prefix: String::new(),
                git_dir: "C:/Proyectos/axfterm/.git".into(),
            })
        );
        let sub = parse("/home/a/repo\r\ncrates/app/\r\n/home/a/repo/.git\r\n");
        assert_eq!(sub.map(|info| info.prefix), Some("crates/app".into()));
        assert_eq!(parse("solo una línea\n"), None);
    }

    #[test]
    fn project_relative_paths() {
        let info = RepoInfo {
            top: "/r".into(),
            prefix: "crates/app".into(),
            git_dir: "/r/.git".into(),
        };
        assert_eq!(
            info.project_rel("crates/app/src/main.rs"),
            Some("src/main.rs")
        );
        assert_eq!(info.project_rel("crates/app"), Some(""));
        assert_eq!(info.project_rel("crates/apple/x"), None);
        assert_eq!(info.from_project("docs/plan.md"), "../../docs/plan.md");
        assert_eq!(info.from_project("crates/app/a.rs"), "a.rs");
    }
}
