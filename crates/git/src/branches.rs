//! Ramas locales y remotas (`for-each-ref`) y validación de nombres.
//!
//! Cada línea de [`FORMAT`] tiene cuatro campos separados por NUL:
//! ref completa, nombre corto, upstream corto y `*` si es la rama actual.

use std::time::Duration;

use crate::Repo;
use crate::cli::{self, GitError};

/// Formato de `for-each-ref`: campos separados por NUL (`%00`).
const FORMAT: &str = "--format=%(refname)%00%(refname:short)%00%(upstream:short)%00%(HEAD)";

/// Una rama local o remota.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BranchRef {
    /// Nombre corto: `main` o `origin/main`.
    pub name: String,
    /// Remoto (`origin`) si es una rama remota.
    pub remote: Option<String>,
    /// Upstream corto de una rama local (`origin/main`).
    pub upstream: Option<String>,
    /// Es la rama de `HEAD`.
    pub current: bool,
}

impl BranchRef {
    /// `true` si es una rama remota.
    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// Nombre sin el remoto: `origin/feat/x` → `feat/x`.
    pub fn local_name(&self) -> &str {
        match &self.remote {
            Some(remote) => self
                .name
                .strip_prefix(remote.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                .unwrap_or(&self.name),
            None => &self.name,
        }
    }
}

/// Lista las ramas locales (primero) y remotas.
pub fn list(repo: &Repo, timeout: Duration) -> Result<Vec<BranchRef>, GitError> {
    cli::run_text(
        repo,
        &["for-each-ref", FORMAT, "refs/heads", "refs/remotes"],
        timeout,
    )
    .map(|text| parse(&text))
}

/// Parsea la salida de `for-each-ref` con [`FORMAT`]. Omite los
/// `<remoto>/HEAD` simbólicos.
pub fn parse(output: &str) -> Vec<BranchRef> {
    let mut local = Vec::new();
    let mut remote = Vec::new();
    for line in output.lines().map(|line| line.trim_end_matches('\r')) {
        let mut fields = line.split('\0');
        let (Some(full), Some(short)) = (fields.next(), fields.next()) else {
            continue;
        };
        let upstream = fields.next().filter(|value| !value.is_empty());
        let current = fields.next() == Some("*");
        if let Some(name) = full.strip_prefix("refs/heads/") {
            local.push(BranchRef {
                name: name.to_owned(),
                remote: None,
                upstream: upstream.map(str::to_owned),
                current,
            });
        } else if let Some(rest) = full.strip_prefix("refs/remotes/") {
            let Some((remote_name, branch)) = rest.split_once('/') else {
                continue;
            };
            if branch == "HEAD" {
                continue;
            }
            remote.push(BranchRef {
                name: if short.is_empty() { rest } else { short }.to_owned(),
                remote: Some(remote_name.to_owned()),
                upstream: None,
                current: false,
            });
        }
    }
    local.extend(remote);
    local
}

/// Motivo por el que un nombre de rama no es válido; `None` si lo parece.
/// Comprobación básica en proceso: el resto lo rechaza git al crearla.
pub fn invalid_name_reason(name: &str) -> Option<&'static str> {
    const FORBIDDEN: &[char] = &['~', '^', ':', '?', '*', '[', '\\'];
    if name.is_empty() {
        return Some("El nombre está vacío");
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Some("El nombre no puede tener espacios");
    }
    if name.contains(FORBIDDEN) {
        return Some("El nombre no puede tener ~ ^ : ? * [ \\");
    }
    if name.starts_with('-') || name.starts_with('/') || name.ends_with('/') {
        return Some("El nombre no puede empezar por - ni empezar o acabar en /");
    }
    if name.contains("..") || name.contains("//") || name.contains("@{") {
        return Some("El nombre no puede tener .., // ni @{");
    }
    if name.ends_with('.') || name.ends_with(".lock") || name == "@" {
        return Some("El nombre no puede acabar en . ni en .lock");
    }
    if name.split('/').any(|part| part.starts_with('.')) {
        return Some("Ningún tramo del nombre puede empezar por .");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_local_and_remote_branches() {
        let output = "refs/heads/main\0main\0origin/main\0*\n\
                      refs/heads/feat/x\0feat/x\0\0 \n\
                      refs/remotes/origin/HEAD\0origin\0\0 \n\
                      refs/remotes/origin/main\0origin/main\0\0 \n\
                      refs/remotes/up/feat/y\0up/feat/y\0\0 \n";
        let branches = parse(output);
        assert_eq!(branches.len(), 4);
        assert_eq!(branches[0].name, "main");
        assert!(branches[0].current);
        assert_eq!(branches[0].upstream.as_deref(), Some("origin/main"));
        assert!(!branches[1].current);
        assert_eq!(branches[1].upstream, None);
        assert_eq!(branches[2].name, "origin/main");
        assert_eq!(branches[2].remote.as_deref(), Some("origin"));
        assert_eq!(branches[3].local_name(), "feat/y");
        assert!(branches[3].is_remote());
    }

    #[test]
    fn local_branches_come_first() {
        let output = "refs/remotes/origin/a\0origin/a\0\0 \nrefs/heads/b\0b\0\0 \n";
        let names: Vec<_> = parse(output).into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["b", "origin/a"]);
    }

    #[test]
    fn branch_names() {
        assert_eq!(invalid_name_reason("feat/login-2"), None);
        assert_eq!(invalid_name_reason("fix_1.2"), None);
        for bad in [
            "", "a b", "a..b", "-x", "x/", "/x", "a~1", "a:b", "x.lock", "a/.b", "@", "a@{1",
        ] {
            assert!(invalid_name_reason(bad).is_some(), "{bad:?} debería fallar");
        }
    }
}
