//! Cierre del árbol de procesos del PTY, por plataforma.

/// Mata el proceso `pid` y sus descendientes.
#[cfg(windows)]
pub(super) fn kill_process_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Mata el proceso `pid` y sus descendientes.
#[cfg(not(windows))]
pub(super) fn kill_process_tree(pid: u32) {
    use std::process::{Command, Stdio};

    // portable-pty crea el hijo en una sesión propia; matar el grupo negativo
    // recorre los descendientes. Si no está disponible, `kill` de la raíz deja
    // el caso documentado de M1 para Unix.
    let group = format!("-{pid}");
    let _ = Command::new("kill")
        .args(["-TERM", "--", &group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("kill")
        .args(["-KILL", "--", &group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
