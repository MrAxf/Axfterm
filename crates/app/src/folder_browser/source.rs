//! De dónde lee carpetas el explorador.

/// Máquina cuyas carpetas se exploran. Los métodos bloquean (procesos, red):
/// se llaman solo desde el executor de fondo, nunca desde el hilo de UI.
pub(crate) trait FolderSource: Send + Sync {
    /// Carpeta de usuario, absoluta. La primera llamada puede conectar.
    fn home(&self) -> Result<String, String>;
    /// Subcarpetas de `dir`, ordenadas sin distinguir mayúsculas.
    fn list(&self, dir: &str) -> Result<Vec<String>, String>;
    /// Ruta canónica de `dir` si es una carpeta legible.
    fn probe(&self, dir: &str) -> Result<String, String>;
    /// Corta lo que siga abierto (la conexión SSH). Por defecto, nada.
    fn shutdown(&self) {}
}

/// Orden de las subcarpetas: sin mayúsculas, sin `.`/`..` ni repetidas,
/// con un tope defensivo.
pub(crate) fn finish_names(mut names: Vec<String>, max: usize) -> Vec<String> {
    names.retain(|name| !name.is_empty() && name != "." && name != "..");
    names.sort_by(|left, right| {
        left.to_lowercase()
            .cmp(&right.to_lowercase())
            .then_with(|| left.cmp(right))
    });
    names.dedup();
    names.truncate(max);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_case_insensitively_without_dots() {
        let names = finish_names(
            ["zeta", "Alfa", ".", "..", "alfa"]
                .map(str::to_owned)
                .to_vec(),
            10,
        );
        assert_eq!(names, ["Alfa", "alfa", "zeta"].map(str::to_owned).to_vec());
    }
}
