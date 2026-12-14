//! Adaptador de procesos para leer el sistema de archivos de una distro WSL.
//!
//! Todo se ejecuta como argv con `wsl.exe -d <distro> -- <programa>`, sin
//! shell, sin ventana y con timeout. Las funciones bloquean: se llaman solo
//! desde el executor de fondo, nunca desde el hilo de UI (ADR 0011).

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Tiempo máximo de una operación con la distro ya arrancada.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Tiempo máximo del primer acceso, que puede arrancar la distro en frío.
pub const COLD_TIMEOUT: Duration = Duration::from_secs(12);

/// Error accionable de una operación WSL.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WslError {
    /// `wsl.exe` no existe o WSL no está instalado.
    #[error("WSL no está disponible: {0}")]
    NotAvailable(String),
    /// El proceso no respondió a tiempo.
    #[error("WSL no respondió a tiempo")]
    Timeout,
    /// La distro no está registrada.
    #[error("la distro «{0}» no existe o no está registrada")]
    UnknownDistro(String),
    /// La ruta no existe.
    #[error("la carpeta «{0}» no existe")]
    MissingPath(String),
    /// La ruta existe pero no se puede leer.
    #[error("no hay permiso para leer «{0}»")]
    PermissionDenied(String),
    /// La ruta existe pero no es una carpeta.
    #[error("«{0}» no es una carpeta")]
    NotADirectory(String),
    /// Cualquier otro fallo, con detalle.
    #[error("{0}")]
    Failed(String),
}

/// `wsl.exe -d <distro> <args…>`.
pub fn command(distro: &str, args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command.args(["-d", distro]).args(args);
    command
}

/// Ejecuta sin ventana, leyendo stdout/stderr en hilos y con timeout.
pub fn run(command: Command, timeout: Duration) -> Result<Output, WslError> {
    run_inner(command, timeout, None)
}

/// Como [`run`], pero escribe `input` en la entrada estándar del proceso
/// (p. ej. el mensaje de `git commit -F -`).
pub fn run_with_input(
    command: Command,
    input: &[u8],
    timeout: Duration,
) -> Result<Output, WslError> {
    run_inner(command, timeout, Some(input.to_vec()))
}

fn run_inner(
    mut command: Command,
    timeout: Duration,
    input: Option<Vec<u8>>,
) -> Result<Output, WslError> {
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| WslError::NotAvailable(error.to_string()))?;
    // La entrada se escribe en otro hilo y se cierra al terminar, para que
    // el proceso vea EOF sin bloquear la espera.
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            use std::io::Write as _;
            let _ = stdin.write_all(&input);
        });
    }
    // Lectura en hilos aparte: una carpeta enorme llenaría la tubería y el
    // proceso no terminaría nunca mientras se espera.
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(15));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WslError::Timeout);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WslError::Failed(error.to_string()));
            }
        }
    };
    let collect = |handle: Option<std::thread::JoinHandle<Vec<u8>>>| {
        handle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default()
    };
    Ok(Output {
        status,
        stdout: collect(stdout),
        stderr: collect(stderr),
    })
}

fn drain(mut reader: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.read_to_end(&mut bytes);
        bytes
    })
}

/// Trozos no vacíos de una salida separada por NUL.
pub fn parse_nul_names(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

/// Traduce el stderr de `wsl.exe` o del programa a un error accionable.
pub fn classify(stderr: &str, distro: &str, path: &str) -> WslError {
    let detail = stderr.trim();
    let lower = detail.to_lowercase();
    if lower.contains("no distribution with the supplied name")
        || lower.contains("distribution not found")
        || lower.contains("no existe ninguna distribución")
        || lower.contains("la distribución no existe")
    {
        return WslError::UnknownDistro(distro.to_owned());
    }
    if lower.contains("permission denied") || lower.contains("operation not permitted") {
        return WslError::PermissionDenied(path.to_owned());
    }
    if lower.contains("no such file") || lower.contains("cannot access") {
        return WslError::MissingPath(path.to_owned());
    }
    if lower.contains("not a directory") {
        return WslError::NotADirectory(path.to_owned());
    }
    if detail.is_empty() {
        WslError::Failed(format!("no se pudo leer «{path}» en {distro}"))
    } else {
        WslError::Failed(detail.lines().next().unwrap_or(detail).to_owned())
    }
}

/// La salida de `wsl.exe` llega en UTF-16LE; la de los programas Linux, en
/// UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    let odd_zeroes = bytes
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|byte| **byte == 0)
        .count();
    let half = bytes.len().div_ceil(2).max(1);
    if bytes.len() >= 2 && odd_zeroes * 2 >= half {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nul_names_keep_spaces_and_unicode() {
        assert_eq!(
            parse_nul_names("carpeta con espacios\0ñandú\0".as_bytes()),
            ["carpeta con espacios", "ñandú"]
                .map(str::to_owned)
                .to_vec()
        );
    }

    #[test]
    fn classify_maps_common_errors() {
        assert_eq!(
            classify("find: '/x': No such file or directory", "Ubuntu", "/x"),
            WslError::MissingPath("/x".into())
        );
        assert_eq!(
            classify("Permission denied", "Ubuntu", "/x"),
            WslError::PermissionDenied("/x".into())
        );
        assert_eq!(
            classify(
                "There is no distribution with the supplied name.",
                "Ubuntu",
                "/x"
            ),
            WslError::UnknownDistro("Ubuntu".into())
        );
    }

    #[test]
    fn decode_handles_utf16_and_utf8() {
        let utf16: Vec<u8> = "hola".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&utf16), "hola");
        assert_eq!(decode("/home/ñu".as_bytes()), "/home/ñu");
    }
}
