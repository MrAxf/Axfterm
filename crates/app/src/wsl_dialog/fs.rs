//! Lectura de carpetas de una distro WSL para el diálogo «Añadir proyecto WSL».
//!
//! Todo se ejecuta como argv con `wsl.exe -d <distro> -- <programa>`, sin
//! shell, sin ventana y con timeout. Las funciones bloquean: se llaman solo
//! desde el executor de fondo, nunca desde el hilo de UI (ADR 0011).

use axf_files::wsl::{
    COLD_TIMEOUT, TIMEOUT, WslError, classify, command as wsl, decode, parse_nul_names, run,
};

use crate::folder_browser::{FolderSource, finish_names};

/// Tope defensivo de subcarpetas por carpeta.
const MAX_DIRS: usize = 20_000;

/// Carpetas de una distro para el explorador.
#[derive(Clone, Debug)]
pub(crate) struct WslSource {
    distro: String,
}

impl WslSource {
    pub(crate) fn new(distro: impl Into<String>) -> Self {
        Self {
            distro: distro.into(),
        }
    }
}

impl FolderSource for WslSource {
    fn home(&self) -> Result<String, String> {
        home_directory(&self.distro).map_err(|error| error.to_string())
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, String> {
        list_directories(&self.distro, dir).map_err(|error| error.to_string())
    }

    fn probe(&self, dir: &str) -> Result<String, String> {
        probe_directory(&self.distro, dir).map_err(|error| error.to_string())
    }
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

fn finish(names: Vec<String>) -> Vec<String> {
    finish_names(names, MAX_DIRS)
}

#[cfg(test)]
mod tests {
    use super::*;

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
