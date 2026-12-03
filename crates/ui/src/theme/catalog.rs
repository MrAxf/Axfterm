//! Catálogo de temas: carga de archivos de usuario y búsqueda por nombre.

use std::path::{Path, PathBuf};

use super::document::{ThemeError, parse_str};
use super::resolved::{Theme, ThemeVariant};

/// Tope de tamaño de un archivo de tema.
pub const MAX_THEME_BYTES: usize = 256 * 1024;

/// Temas disponibles y errores legibles de los que no cargaron.
#[derive(Clone, Debug, Default)]
pub struct ThemeCatalog {
    /// Temas cargados, ordenados por nombre.
    pub themes: Vec<Theme>,
    /// Errores legibles, uno por archivo.
    pub errors: Vec<ThemeError>,
}

impl ThemeCatalog {
    /// Busca un tema por nombre exacto.
    pub fn find(&self, name: &str) -> Option<&Theme> {
        self.themes.iter().find(|theme| theme.meta.name == name)
    }

    /// Busca la variante de una familia (`One` + `Light` → `One Light`).
    pub fn counterpart(&self, family: &str, variant: ThemeVariant) -> Option<&Theme> {
        self.themes
            .iter()
            .find(|theme| theme.meta.family == family && theme.meta.variant == variant)
    }

    /// Añade temas sin duplicar nombres (los ya presentes ganan).
    pub fn extend_unique(&mut self, themes: impl IntoIterator<Item = Theme>) {
        for theme in themes {
            if self.find(&theme.meta.name).is_none() {
                self.themes.push(theme);
            }
        }
        self.themes.sort_by(|a, b| a.meta.name.cmp(&b.meta.name));
    }
}

/// Lee y valida un archivo de tema. Hace E/S: llamar fuera del hilo de UI.
pub fn load_file(path: &Path) -> Result<Theme, ThemeError> {
    let io_error = |error: std::io::Error| ThemeError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    };
    let metadata = std::fs::metadata(path).map_err(io_error)?;
    if metadata.len() > MAX_THEME_BYTES as u64 {
        return Err(ThemeError::TooLarge {
            path: path.display().to_string(),
            limit: MAX_THEME_BYTES,
        });
    }
    let source = std::fs::read_to_string(path).map_err(io_error)?;
    parse_str(&source, &path.display().to_string())
}

/// Carga todos los `*.toml` visibles de un directorio, en orden de nombre.
///
/// Un archivo inválido no impide cargar el resto: su error queda en
/// [`ThemeCatalog::errors`]. Hace E/S: llamar fuera del hilo de UI.
pub fn load_dir(dir: &Path) -> ThemeCatalog {
    let mut catalog = ThemeCatalog::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return catalog;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_theme_file(path))
        .collect();
    paths.sort();
    for path in paths {
        match load_file(&path) {
            Ok(theme) => catalog.themes.push(theme),
            Err(error) => catalog.errors.push(error),
        }
    }
    catalog
}

/// `*.toml` que no sea oculto ni copia de respaldo de un editor.
fn is_theme_file(path: &Path) -> bool {
    let is_toml = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"));
    let visible = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| !name.starts_with('.') && !name.ends_with('~'));
    is_toml && visible
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::document::tests::MINIMAL;

    #[test]
    fn load_dir_keeps_valid_themes_and_reports_bad_files() {
        let dir = std::env::temp_dir().join(format!(
            "axfterm-themes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("bueno.toml"), MINIMAL).expect("tema bueno");
        std::fs::write(dir.join("roto.toml"), "esto no es toml").expect("tema roto");
        std::fs::write(dir.join(".oculto.toml"), MINIMAL).expect("oculto");
        let catalog = load_dir(&dir);
        assert_eq!(catalog.themes.len(), 1);
        assert_eq!(catalog.errors.len(), 1);
        assert_eq!(catalog.themes[0].meta.name, "Test");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_dir_is_an_empty_catalog() {
        let catalog = load_dir(Path::new("no/existe/axfterm-themes"));
        assert!(catalog.themes.is_empty());
        assert!(catalog.errors.is_empty());
    }

    #[test]
    fn extend_unique_keeps_the_first_theme_with_a_name() {
        let mut catalog = ThemeCatalog::default();
        let first = Theme::fallback();
        let mut second = Theme::fallback();
        second.meta.author = Some("otro".into());
        catalog.extend_unique([first.clone(), second]);
        assert_eq!(catalog.themes.len(), 1);
        assert_eq!(catalog.themes[0], first);
    }
}
