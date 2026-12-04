//! Procesos: escaneo del sistema (`scan`) y matcher puro sobre el árbol
//! (`tree`).
//!
//! El escáner solo produce datos; toda la decisión vive en el matcher, que se
//! prueba con snapshots sintéticos.

mod scan;
mod tree;

use std::time::SystemTime;

pub use scan::ProcessScanner;
pub use tree::{DetectedAgent, ProcessSnapshot, ProcessTree};

/// Proceso observado en un instante.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    /// PID.
    pub pid: u32,
    /// PID del padre, si el sistema lo conoce.
    pub parent: Option<u32>,
    /// Nombre del ejecutable (puede incluir `.exe`).
    pub name: String,
    /// Línea de comandos completa.
    pub argv: Vec<String>,
    /// Momento en que arrancó el proceso, si el sistema lo informa. Sirve para
    /// asociar el agente con el fichero de sesión que creó.
    pub start_time: Option<SystemTime>,
    /// Directorio de trabajo del proceso, si el sistema lo informa.
    pub cwd: Option<String>,
}

impl ProcessInfo {
    /// Construye un proceso para snapshots de test o diagnóstico.
    pub fn new(
        pid: u32,
        parent: Option<u32>,
        name: impl Into<String>,
        argv: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            pid,
            parent,
            name: name.into(),
            argv: argv.into_iter().map(Into::into).collect(),
            start_time: None,
            cwd: None,
        }
    }

    /// Fija el momento de arranque (tests y diagnóstico).
    #[must_use]
    pub fn started_at(mut self, start_time: SystemTime) -> Self {
        self.start_time = Some(start_time);
        self
    }
}

/// Nombre base en minúsculas, sin ruta, comillas ni `.exe`.
pub(crate) fn stem(value: &str) -> String {
    let name = value
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(value)
        .trim_matches('"')
        .to_ascii_lowercase();
    match name.strip_suffix(".exe") {
        Some(base) => base.to_owned(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::stem;

    #[test]
    fn stem_strips_path_quotes_and_exe() {
        assert_eq!(stem(r"C:\Tools\Claude.EXE"), "claude");
        assert_eq!(stem("\"/usr/bin/codex\""), "codex");
        assert_eq!(stem("opencode2"), "opencode2");
        assert_eq!(stem("cli.js"), "cli.js");
    }
}
