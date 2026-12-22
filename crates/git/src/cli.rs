//! Ejecución de `git`: sin ventana, con timeout y con errores accionables.

use std::time::Duration;

use axf_files::wsl::{self, WslError};

use crate::Repo;

/// Tiempo máximo de una consulta (`status`, `diff --numstat`…).
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(10);
/// Tiempo máximo de la primera consulta en WSL (puede arrancar la distro).
pub const COLD_TIMEOUT: Duration = Duration::from_secs(20);
/// Tiempo máximo de una orden (`add`, `restore`, `commit` con hooks…).
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(60);
/// Tiempo máximo de una orden de red (`fetch`, `pull`, `push`).
pub const REMOTE_TIMEOUT: Duration = Duration::from_secs(120);

/// Fallo accionable de git.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    /// El ejecutable no existe (local o en la distro).
    #[error("no se encontró «{0}»")]
    GitMissing(String),
    /// La raíz del proyecto no está dentro de un repositorio.
    #[error("no es un repositorio git")]
    NotARepo,
    /// No respondió a tiempo.
    #[error("git no respondió a tiempo")]
    Timeout,
    /// El remoto pidió credenciales o las rechazó; en segundo plano no se
    /// pueden introducir.
    #[error("el remoto necesita credenciales ({0})")]
    Auth(String),
    /// Cualquier otro fallo, con la primera línea de stderr.
    #[error("{0}")]
    Failed(String),
}

impl GitError {
    /// Detalle para mostrar bajo el título del estado vacío.
    pub fn detail(&self) -> String {
        match self {
            Self::GitMissing(git) => {
                format!("Instala git o ajusta git.binary (ahora «{git}»).")
            }
            Self::NotARepo => "La carpeta del proyecto no está bajo control de versiones.".into(),
            Self::Timeout => "Se reintentará en breve.".into(),
            Self::Auth(detail) => detail.clone(),
            Self::Failed(detail) => detail.clone(),
        }
    }

    /// `true` si reintentar no sirve hasta que cambie algo fuera (no hay
    /// repo o no hay git): se sondea con la espera máxima.
    pub fn is_permanent(&self) -> bool {
        matches!(self, Self::GitMissing(_) | Self::NotARepo)
    }
}

/// Fragmentos de stderr que indican que la carpeta no es un repo.
const NOT_A_REPO: &[&str] = &["not a git repository", "no es un repositorio git"];

/// Fragmentos de stderr que indican que git no existe.
const GIT_MISSING: &[&str] = &[
    "command not found",
    "is not recognized as",
    "no se reconoce como",
    "execvpe(",
    "could not be found in this wsl",
];

/// Fragmentos de stderr que indican que faltan credenciales o se rechazaron.
const AUTH: &[&str] = &[
    "authentication failed",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "permission denied (publickey",
    "host key verification failed",
    "invalid username or password",
];

/// Ejecuta `git args…` en la raíz y devuelve stdout (UTF-8, con NUL si se
/// pidió `-z`) si termina bien.
pub fn run(repo: &Repo, args: &[&str], timeout: Duration) -> Result<Vec<u8>, GitError> {
    finish(repo, wsl::run(repo.command(args), timeout))
}

/// Como [`run`], escribiendo `input` en la entrada estándar.
pub fn run_with_input(
    repo: &Repo,
    args: &[&str],
    input: &str,
    timeout: Duration,
) -> Result<Vec<u8>, GitError> {
    finish(
        repo,
        wsl::run_with_input(repo.command(args), input.as_bytes(), timeout),
    )
}

/// Como [`run`] o [`run_with_input`], sobre el archivo de índice `index` en
/// lugar del del repo.
pub fn run_with_index(
    repo: &Repo,
    index: &str,
    args: &[&str],
    input: Option<&str>,
    timeout: Duration,
) -> Result<Vec<u8>, GitError> {
    let command = repo.command_with_index(args, Some(index));
    finish(
        repo,
        match input {
            Some(input) => wsl::run_with_input(command, input.as_bytes(), timeout),
            None => wsl::run(command, timeout),
        },
    )
}

/// Ejecuta y devuelve stdout como texto.
pub fn run_text(repo: &Repo, args: &[&str], timeout: Duration) -> Result<String, GitError> {
    run(repo, args, timeout).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn finish(
    repo: &Repo,
    output: Result<std::process::Output, WslError>,
) -> Result<Vec<u8>, GitError> {
    let output = output.map_err(|error| match error {
        WslError::Timeout => GitError::Timeout,
        WslError::NotAvailable(_) if repo.distro().is_none() => {
            GitError::GitMissing(repo.git().to_owned())
        }
        other => GitError::Failed(other.to_string()),
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    // wsl.exe escribe sus errores en UTF-16; git, en UTF-8.
    let stderr = wsl::decode(&output.stderr);
    Err(classify(&stderr, output.status.code(), repo.git()))
}

/// Traduce el stderr de una orden fallida.
pub fn classify(stderr: &str, code: Option<i32>, git: &str) -> GitError {
    let detail = stderr.trim();
    let lower = detail.to_lowercase();
    if NOT_A_REPO.iter().any(|pattern| lower.contains(pattern)) {
        return GitError::NotARepo;
    }
    if code == Some(127) || GIT_MISSING.iter().any(|pattern| lower.contains(pattern)) {
        return GitError::GitMissing(git.to_owned());
    }
    if AUTH.iter().any(|pattern| lower.contains(pattern)) {
        return GitError::Auth(first_line(detail));
    }
    if detail.is_empty() {
        GitError::Failed(format!("«{git}» terminó con código {}", code.unwrap_or(-1)))
    } else {
        GitError::Failed(first_line(detail))
    }
}

/// Primera línea no vacía, sin el prefijo `fatal:`/`error:` de git.
fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(text);
    ["fatal: ", "error: "]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
        .unwrap_or(line)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_a_repo_is_recognized() {
        assert_eq!(
            classify(
                "fatal: not a git repository (or any of the parent directories): .git",
                Some(128),
                "git"
            ),
            GitError::NotARepo
        );
    }

    #[test]
    fn missing_git_is_recognized() {
        assert_eq!(
            classify("bash: git: command not found", Some(127), "git"),
            GitError::GitMissing("git".into())
        );
        assert_eq!(
            classify(
                "<3>WSL (12) ERROR: CreateProcessCommon:640: execvpe(git) failed: No such file or directory",
                Some(1),
                "git"
            ),
            GitError::GitMissing("git".into())
        );
    }

    #[test]
    fn other_failures_keep_first_line_without_prefix() {
        assert_eq!(
            classify(
                "\nerror: pathspec 'x' did not match any file(s) known to git\nmore",
                Some(1),
                "git"
            ),
            GitError::Failed("pathspec 'x' did not match any file(s) known to git".into())
        );
        assert!(matches!(classify("", Some(2), "git"), GitError::Failed(_)));
    }

    #[test]
    fn auth_failures_are_recognized() {
        assert!(matches!(
            classify(
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
                Some(128),
                "git"
            ),
            GitError::Auth(_)
        ));
        assert!(matches!(
            classify(
                "git@github.com: Permission denied (publickey).",
                Some(128),
                "git"
            ),
            GitError::Auth(_)
        ));
    }

    #[test]
    fn permanent_errors() {
        assert!(GitError::NotARepo.is_permanent());
        assert!(!GitError::Timeout.is_permanent());
    }
}
