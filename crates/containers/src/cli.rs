//! Ejecución del CLI: sin ventana, con timeout y con errores accionables.

use std::time::Duration;

use axf_files::wsl::{self, WslError};

use crate::Engine;

/// Tiempo máximo de una consulta (`ps`, `inspect`, `version`).
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(8);
/// Tiempo máximo de una orden de ciclo de vida (`stop` espera 10 s al
/// contenedor antes de matarlo).
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(30);

/// Fallo accionable del CLI.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CliError {
    /// El ejecutable no existe (local o en la distro).
    #[error("no se encontró «{0}»")]
    CliMissing(String),
    /// El CLI existe pero el daemon no responde (Docker Desktop parado).
    #[error("el daemon no está en marcha")]
    DaemonDown(String),
    /// No respondió a tiempo.
    #[error("el CLI no respondió a tiempo")]
    Timeout,
    /// Cualquier otro fallo, con la primera línea de stderr.
    #[error("{0}")]
    Failed(String),
}

impl CliError {
    /// Detalle para mostrar bajo el título del estado vacío.
    pub fn detail(&self) -> String {
        match self {
            Self::CliMissing(cli) => {
                format!("Instala Docker o ajusta containers.cli (ahora «{cli}»).")
            }
            Self::DaemonDown(detail) => detail.clone(),
            Self::Timeout => "Puede estar arrancando; se reintentará.".to_owned(),
            Self::Failed(detail) => detail.clone(),
        }
    }

    /// `true` si el engine no está disponible (no es un fallo de una orden).
    pub fn is_unavailable(&self) -> bool {
        matches!(
            self,
            Self::CliMissing(_) | Self::DaemonDown(_) | Self::Timeout
        )
    }
}

/// Fragmentos de stderr que indican que el daemon no responde.
const DAEMON_DOWN: &[&str] = &[
    "cannot connect to the docker daemon",
    "error during connect",
    "docker_engine",
    "dockerdesktoplinuxengine",
    "is the docker daemon running",
    "docker desktop is not running",
    "cannot connect to podman",
    "unable to connect to podman",
];

/// Fragmentos de stderr que indican que el CLI no existe.
const CLI_MISSING: &[&str] = &[
    "command not found",
    "could not be found in this wsl",
    "is not recognized as",
];

/// Ejecuta `cli args…` y devuelve stdout si termina bien.
pub fn run(engine: &Engine, args: &[&str], timeout: Duration) -> Result<String, CliError> {
    let output = wsl::run(engine.command(args), timeout).map_err(|error| match error {
        WslError::Timeout => CliError::Timeout,
        WslError::NotAvailable(_) if engine.distro().is_none() => {
            CliError::CliMissing(engine.cli().to_owned())
        }
        other => CliError::Failed(other.to_string()),
    })?;
    if output.status.success() {
        return Ok(wsl::decode(&output.stdout));
    }
    let stderr = wsl::decode(&output.stderr);
    Err(classify(&stderr, output.status.code(), engine.cli()))
}

/// Traduce el stderr de una orden fallida.
pub fn classify(stderr: &str, code: Option<i32>, cli: &str) -> CliError {
    let detail = stderr.trim();
    let lower = detail.to_lowercase();
    if DAEMON_DOWN.iter().any(|pattern| lower.contains(pattern)) {
        return CliError::DaemonDown(first_line(detail));
    }
    if code == Some(127) || CLI_MISSING.iter().any(|pattern| lower.contains(pattern)) {
        return CliError::CliMissing(cli.to_owned());
    }
    if detail.is_empty() {
        CliError::Failed(format!("«{cli}» terminó con código {}", code.unwrap_or(-1)))
    } else {
        CliError::Failed(first_line(detail))
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(text)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_down_is_recognized() {
        let stderr = "error during connect: this error may indicate that the docker daemon is not running: Get \"http://%2F%2F.%2Fpipe%2FdockerDesktopLinuxEngine/v1.47/containers/json\"";
        assert!(matches!(
            classify(stderr, Some(1), "docker"),
            CliError::DaemonDown(_)
        ));
        let unix = "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?";
        assert!(matches!(
            classify(unix, Some(1), "docker"),
            CliError::DaemonDown(_)
        ));
    }

    #[test]
    fn missing_cli_is_recognized() {
        assert_eq!(
            classify("bash: docker: command not found", Some(127), "docker"),
            CliError::CliMissing("docker".into())
        );
        assert_eq!(
            classify(
                "The command 'docker' could not be found in this WSL 2 distro.",
                Some(1),
                "docker"
            ),
            CliError::CliMissing("docker".into())
        );
    }

    #[test]
    fn other_failures_keep_first_line() {
        assert_eq!(
            classify(
                "\nError response from daemon: No such container: x\nmore",
                Some(1),
                "docker"
            ),
            CliError::Failed("Error response from daemon: No such container: x".into())
        );
        assert!(matches!(
            classify("", Some(2), "docker"),
            CliError::Failed(_)
        ));
    }

    #[test]
    fn unavailable_errors() {
        assert!(CliError::Timeout.is_unavailable());
        assert!(!CliError::Failed("x".into()).is_unavailable());
    }
}
