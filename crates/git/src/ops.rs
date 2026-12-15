//! Argv de cada orden. Las rutas son relativas a la raíz del repo y van como
//! pathspec `:(top,literal)`, que no depende del directorio de trabajo ni
//! interpreta comodines.

use std::time::Duration;

use crate::Repo;
use crate::cli::{self, ACTION_TIMEOUT, GitError};
use crate::discover::RepoInfo;
use crate::status::{FileStatus, Group, StatusKind};

/// Pathspec literal relativo a la raíz del repo.
pub fn pathspec(path: &str) -> String {
    format!(":(top,literal){path}")
}

fn with_paths(base: &[&str], paths: &[String]) -> Vec<String> {
    base.iter()
        .map(|arg| (*arg).to_owned())
        .chain(std::iter::once("--".to_owned()))
        .chain(paths.iter().map(|path| pathspec(path)))
        .collect()
}

/// `add -- <rutas>`.
pub fn stage(paths: &[String]) -> Vec<String> {
    with_paths(&["add", "-A"], paths)
}

/// Quita del índice. En un repo sin commits no hay `HEAD` al que volver:
/// se usa `rm --cached`.
pub fn unstage(paths: &[String], initial: bool) -> Vec<String> {
    if initial {
        with_paths(&["rm", "--cached", "-r", "--quiet"], paths)
    } else {
        with_paths(&["restore", "--staged"], paths)
    }
}

/// Descarta los cambios sin preparar de archivos con seguimiento.
pub fn discard_tracked(paths: &[String]) -> Vec<String> {
    with_paths(&["restore", "--worktree"], paths)
}

/// Borra archivos (y carpetas) sin seguimiento.
pub fn discard_untracked(paths: &[String]) -> Vec<String> {
    with_paths(&["clean", "-f", "-d"], paths)
}

/// `add -A`: todo el repo.
pub fn stage_all() -> Vec<String> {
    vec!["add".into(), "-A".into()]
}

/// `commit -F -`: el mensaje va por la entrada estándar.
pub const COMMIT: &[&str] = &["commit", "--quiet", "-F", "-"];

/// Ejecuta una orden de [`stage`], [`unstage`]… en segundo plano.
pub fn run(repo: &Repo, args: &[String]) -> Result<(), GitError> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    cli::run(repo, &args, ACTION_TIMEOUT).map(|_| ())
}

/// Confirma lo preparado con `message`.
pub fn commit(repo: &Repo, message: &str, timeout: Duration) -> Result<(), GitError> {
    cli::run_with_input(repo, COMMIT, message, timeout).map(|_| ())
}

/// `switch <rama>`: cambia a una rama local.
pub fn switch(branch: &str) -> Vec<String> {
    vec!["switch".into(), branch.into()]
}

/// `switch --track <remoto/rama>`: crea la rama local que sigue a la
/// remota y cambia a ella.
pub fn switch_track(remote_branch: &str) -> Vec<String> {
    vec!["switch".into(), "--track".into(), remote_branch.into()]
}

/// `switch -c <rama>`: crea una rama desde `HEAD` y cambia a ella.
pub fn create_branch(branch: &str) -> Vec<String> {
    vec!["switch".into(), "-c".into(), branch.into()]
}

/// Argumentos de `git` (sin el ejecutable) para ver el diff de `file` tal
/// como está en `group`, en una pestaña cuyo cwd es la raíz del proyecto.
/// `pager` vacío desactiva el paginador.
pub fn diff_args(file: &FileStatus, group: Group, info: &RepoInfo, pager: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let pager = pager.trim();
    if pager.is_empty() {
        args.push("--no-pager".into());
    } else {
        args.extend(["-c".into(), format!("core.pager={pager}")]);
    }
    args.extend(["diff".into(), "--color=always".into()]);
    match group {
        Group::Untracked => {
            // `--no-index` no admite pathspecs: ruta vista desde el cwd.
            let path = info.from_project(file.path.trim_end_matches('/'));
            args.extend(["--no-index".into(), "--".into(), "/dev/null".into(), path]);
            return args;
        }
        Group::Staged => args.extend(["--cached".into(), "-M".into()]),
        Group::Changes | Group::Conflicts => {}
    }
    args.push("--".into());
    if file.kind == StatusKind::Renamed
        && group == Group::Staged
        && let Some(orig) = &file.orig_path
    {
        args.push(pathspec(orig));
    }
    args.push(pathspec(&file.path));
    args
}

/// Argumentos de `git` para ver en una pestaña lo que cambió `commit`:
/// entero (`path` vacío) o solo un archivo (con su ruta anterior si se
/// renombró). `pager` vacío desactiva el paginador.
pub fn show_args(commit: &str, path: Option<(&str, Option<&str>)>, pager: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let pager = pager.trim();
    if pager.is_empty() {
        args.push("--no-pager".into());
    } else {
        args.extend(["-c".into(), format!("core.pager={pager}")]);
    }
    args.extend([
        "show".into(),
        "--color=always".into(),
        "-M".into(),
        "--first-parent".into(),
        commit.to_owned(),
    ]);
    if let Some((path, orig)) = path {
        args.push("--".into());
        if let Some(orig) = orig {
            args.push(pathspec(orig));
        }
        args.push(pathspec(path));
    }
    args
}

/// Argumentos de las órdenes de red, que se ven en una pestaña.
pub fn remote_args(kind: Remote) -> Vec<String> {
    match kind {
        Remote::Push => vec!["push".into()],
        Remote::Pull => vec!["pull".into()],
        Remote::Fetch => vec!["fetch".into(), "--prune".into()],
    }
}

/// Orden de red.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remote {
    /// `git push`.
    Push,
    /// `git pull`.
    Pull,
    /// `git fetch --prune`.
    Fetch,
}

impl Remote {
    /// Título de la pestaña.
    pub fn title(self) -> &'static str {
        match self {
            Self::Push => "git push",
            Self::Pull => "git pull",
            Self::Fetch => "git fetch",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Change;

    fn file(path: &str, kind: StatusKind) -> FileStatus {
        FileStatus {
            path: path.into(),
            orig_path: None,
            index: Change::Modified,
            worktree: Change::Unmodified,
            kind,
        }
    }

    fn info(prefix: &str) -> RepoInfo {
        RepoInfo {
            top: "/r".into(),
            prefix: prefix.into(),
            git_dir: "/r/.git".into(),
        }
    }

    #[test]
    fn path_ops_use_literal_top_pathspecs() {
        let paths = vec!["a b/c*.rs".to_owned()];
        assert_eq!(
            stage(&paths),
            ["add", "-A", "--", ":(top,literal)a b/c*.rs"]
        );
        assert_eq!(
            unstage(&paths, false),
            ["restore", "--staged", "--", ":(top,literal)a b/c*.rs"]
        );
        assert_eq!(
            unstage(&paths, true)[..3],
            ["rm".to_owned(), "--cached".into(), "-r".into()]
        );
        assert_eq!(
            discard_untracked(&paths)[..3],
            ["clean".to_owned(), "-f".into(), "-d".into()]
        );
    }

    #[test]
    fn branch_ops() {
        assert_eq!(switch("main"), ["switch", "main"]);
        assert_eq!(switch_track("origin/x"), ["switch", "--track", "origin/x"]);
        assert_eq!(create_branch("feat/y"), ["switch", "-c", "feat/y"]);
    }

    #[test]
    fn diff_of_each_group() {
        let modified = file("src/a.rs", StatusKind::Ordinary);
        assert_eq!(
            diff_args(&modified, Group::Changes, &info(""), ""),
            [
                "--no-pager",
                "diff",
                "--color=always",
                "--",
                ":(top,literal)src/a.rs"
            ]
        );
        assert_eq!(
            diff_args(&modified, Group::Staged, &info(""), "delta")[..4],
            [
                "-c".to_owned(),
                "core.pager=delta".into(),
                "diff".into(),
                "--color=always".into()
            ]
        );
        let untracked = file("docs/nuevo.md", StatusKind::Untracked);
        assert_eq!(
            diff_args(&untracked, Group::Untracked, &info("crates/app"), "")[3..],
            [
                "--no-index".to_owned(),
                "--".into(),
                "/dev/null".into(),
                "../../docs/nuevo.md".into()
            ]
        );
        let mut renamed = file("b.rs", StatusKind::Renamed);
        renamed.orig_path = Some("a.rs".into());
        let args = diff_args(&renamed, Group::Staged, &info(""), "");
        assert!(args.ends_with(&[":(top,literal)a.rs".into(), ":(top,literal)b.rs".into()]));
    }
}
