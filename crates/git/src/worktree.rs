//! `git worktree list --porcelain`: worktrees del repo (base de M15).
//!
//! Bloques separados por una línea vacía:
//!
//! ```text
//! worktree /ruta
//! HEAD <sha>
//! branch refs/heads/main      (o «detached», «bare»)
//! locked [motivo]
//! prunable [motivo]
//! ```

use std::time::Duration;

use crate::Repo;
use crate::cli::{self, GitError};

/// Un worktree.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Worktree {
    /// Carpeta (en el formato del sistema donde corre git).
    pub path: String,
    /// Commit de HEAD.
    pub head: Option<String>,
    /// Rama sin `refs/heads/`; `None` si está separado o es bare.
    pub branch: Option<String>,
    /// Repo bare.
    pub bare: bool,
    /// Bloqueado.
    pub locked: bool,
    /// Git lo considera podable (la carpeta ya no existe).
    pub prunable: bool,
}

/// Lista los worktrees del repo.
pub fn list(repo: &Repo, timeout: Duration) -> Result<Vec<Worktree>, GitError> {
    cli::run_text(repo, &["worktree", "list", "--porcelain"], timeout).map(|text| parse(&text))
}

/// Parsea la salida de `worktree list --porcelain`.
pub fn parse(output: &str) -> Vec<Worktree> {
    let mut worktrees = Vec::new();
    let mut current: Option<Worktree> = None;
    for line in output.lines().map(|line| line.trim_end_matches('\r')) {
        if line.is_empty() {
            worktrees.extend(current.take());
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            worktrees.extend(current.take());
            current = Some(Worktree {
                path: value.to_owned(),
                ..Worktree::default()
            });
            continue;
        }
        let Some(worktree) = current.as_mut() else {
            continue;
        };
        match key {
            "HEAD" => worktree.head = Some(value.to_owned()),
            "branch" => {
                worktree.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).into());
            }
            "bare" => worktree.bare = true,
            "locked" => worktree.locked = true,
            "prunable" => worktree.prunable = true,
            _ => {}
        }
    }
    worktrees.extend(current);
    worktrees
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_main_linked_and_detached() {
        let output = "worktree C:/Proyectos/axfterm\nHEAD 2b4193b\nbranch refs/heads/main\n\nworktree C:/Proyectos/axfterm.worktrees/axf-claude-1\nHEAD 3c5d6e7\nbranch refs/heads/axf/claude-1\nlocked\n\nworktree /tmp/x\nHEAD 4d\ndetached\nprunable gitdir file points to non-existent location\n";
        let list = parse(output);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[1].branch.as_deref(), Some("axf/claude-1"));
        assert!(list[1].locked);
        assert_eq!(list[2].branch, None);
        assert!(list[2].prunable);
    }

    #[test]
    fn bare_repo() {
        let list = parse("worktree /srv/repo.git\nbare\n");
        assert_eq!(list.len(), 1);
        assert!(list[0].bare);
    }
}
