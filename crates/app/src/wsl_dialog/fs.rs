//! Adaptador de procesos para leer carpetas de una distro WSL.
//!
//! Todo se ejecuta como argv con `wsl.exe -d <distro> -- <programa>`, sin
//! shell, sin ventana y con timeout. Las funciones bloquean: se llaman solo
//! desde el executor de fondo, nunca desde el hilo de UI (ADR 0011).

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Tiempo máximo de una operación con la distro ya arrancada.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Tiempo máximo del primer acceso, que puede arrancar la distro en frío.
const COLD_TIMEOUT: Duration = Duration::from_secs(12);
/// Tope defensivo de subcarpetas por carpeta.
const MAX_DIRS: usize = 20_000;

/// Error accionable de una operación WSL.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum WslError {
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

/// Home del usuario por defecto de la distro.
pub(crate) fn home_directory(distro: &str) -> Result<String, WslError> {
    let output = run(
        wsl(distro, &["--cd", "~", "--", "/bin/pwd", "-P"]),
        COLD_TIMEOUT,
    )?;
    let home = decode(&output.stdout);
    let home = home.trim();
    if output.status.success() && home.starts_with('/') {
        return Ok(home.to_owned());
    }
    Err(classify(&decode(&output.stderr), distro, "~"))
}

/// Subcarpetas de `path` (siguiendo symlinks), ordenadas sin distinguir
/// mayúsculas.
///
/// `find -printf` separa por NUL y admite espacios, UTF-8 y saltos de línea en
/// los nombres. Si la distro no trae GNU find, se usa `ls -1p`.
pub(crate) fn list_directories(distro: &str, path: &str) -> Result<Vec<String>, WslError> {
    let output = run(
        wsl(
            distro,
            &[
                "--",
                "/usr/bin/find",
                "-L",
                path,
                "-mindepth",
                "1",
                "-maxdepth",
                "1",
                "-type",
                "d",
                "-printf",
                // `wsl.exe` consume una barra invertida al reenviar argv: se
                // envían dos para que `find` reciba `\0`.
                "%f\\\\0",
            ],
        ),
        COLD_TIMEOUT,
    )?;
    let stderr = decode(&output.stderr);
    if output.status.success() {
        return Ok(finish(parse_nul_names(&output.stdout)));
    }
    if output.status.code() == Some(127)
        || stderr.contains("unknown predicate")
        || stderr.contains("not found")
    {
        return list_with_ls(distro, path);
    }
    // `find` sale con error si una subcarpeta no se puede leer, pero lista
    // las demás: si hay nombres, valen.
    let names = parse_nul_names(&output.stdout);
    if !names.is_empty() {
        return Ok(finish(names));
    }
    Err(classify(&stderr, distro, path))
}

fn list_with_ls(distro: &str, path: &str) -> Result<Vec<String>, WslError> {
    let output = run(wsl(distro, &["--", "/bin/ls", "-1pA", "--", path]), TIMEOUT)?;
    if !output.status.success() {
        return Err(classify(&decode(&output.stderr), distro, path));
    }
    let names = decode(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_suffix('/'))
        .map(str::to_owned)
        .collect();
    Ok(finish(names))
}

/// Comprueba que `path` es una carpeta legible y devuelve su ruta canónica.
///
/// No se fía de `pwd` a solas: con un `--cd` inválido WSL imprime el error y
/// puede ejecutar `pwd` desde `/` con código 0.
pub(crate) fn probe_directory(distro: &str, path: &str) -> Result<String, WslError> {
    let output = run(
        wsl(distro, &["--", "/usr/bin/realpath", "-e", "--", path]),
        COLD_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(classify(&decode(&output.stderr), distro, path));
    }
    let canonical = decode(&output.stdout).trim().to_owned();
    if !canonical.starts_with('/') {
        return Err(WslError::Failed(format!(
            "«{path}» se resolvió a una ruta no absoluta: «{canonical}»"
        )));
    }
    let output = run(
        wsl(distro, &["--", "/usr/bin/test", "-d", &canonical]),
        TIMEOUT,
    )?;
    if output.status.success() {
        Ok(canonical)
    } else {
        Err(WslError::NotADirectory(canonical))
    }
}

fn wsl(distro: &str, args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command.args(["-d", distro]).args(args);
    command
}

fn run(mut command: Command, timeout: Duration) -> Result<Output, WslError> {
    command
        .stdin(Stdio::null())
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

fn parse_nul_names(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

fn finish(mut names: Vec<String>) -> Vec<String> {
    names.retain(|name| !name.is_empty() && name != "." && name != "..");
    names.sort_by(|left, right| {
        left.to_lowercase()
            .cmp(&right.to_lowercase())
            .then_with(|| left.cmp(right))
    });
    names.dedup();
    names.truncate(MAX_DIRS);
    names
}

fn classify(stderr: &str, distro: &str, path: &str) -> WslError {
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
fn decode(bytes: &[u8]) -> String {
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
    fn names_are_sorted_case_insensitively_without_dots() {
        let names = finish(
            ["zeta", "Alfa", ".", "..", "alfa"]
                .map(str::to_owned)
                .to_vec(),
        );
        assert_eq!(names, ["Alfa", "alfa", "zeta"].map(str::to_owned).to_vec());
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

    #[cfg(windows)]
    #[test]
    #[ignore = "requiere WSL instalado en el equipo"]
    fn real_wsl_roundtrip() {
        let distro = axf_config::wsl_distros()
            .ok()
            .and_then(|distros| distros.into_iter().next())
            .expect("alguna distro");
        let home = home_directory(&distro).expect("home");
        assert_eq!(probe_directory(&distro, &home).expect("home válido"), home);
        let names = list_directories(&distro, "/").expect("lista /");
        assert!(names.iter().any(|name| name == "home"), "{names:?}");
        assert!(matches!(
            probe_directory(&distro, "/axfterm/no-existe"),
            Err(WslError::MissingPath(_))
        ));
    }
}
