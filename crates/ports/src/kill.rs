//! Cierre del proceso dueño de un puerto y de sus descendientes.

use crate::PortsError;
use crate::system::is_reserved_pid;

/// Mata `pid` y sus descendientes. Rechaza los pids reservados y el propio
/// Axfterm. Bloquea: llamar desde el executor de fondo.
pub fn kill_tree(pid: u32) -> Result<(), PortsError> {
    if is_reserved_pid(pid) || pid == std::process::id() {
        return Err(PortsError::Protected(pid));
    }
    let output = command(pid)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| PortsError::KillFailed(error.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let mut detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if detail.is_empty() {
        detail = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    if detail.is_empty() {
        detail = format!("código {}", output.status.code().unwrap_or(-1));
    }
    Err(PortsError::KillFailed(detail))
}

/// `taskkill /PID n /T /F` sin ventana.
#[cfg(windows)]
fn command(pid: u32) -> std::process::Command {
    use std::os::windows::process::CommandExt as _;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("taskkill");
    command
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// `kill -TERM pid`.
#[cfg(not(windows))]
fn command(pid: u32) -> std::process::Command {
    let mut command = std::process::Command::new("kill");
    command.args(["-TERM", &pid.to_string()]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_protected_processes() {
        assert_eq!(kill_tree(0), Err(PortsError::Protected(0)));
        assert_eq!(kill_tree(4), Err(PortsError::Protected(4)));
        let own = std::process::id();
        assert_eq!(kill_tree(own), Err(PortsError::Protected(own)));
    }
}
