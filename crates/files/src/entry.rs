//! Entradas del árbol y rutas relativas al proyecto.
//!
//! Una ruta relativa es texto con `/` como separador y `""` para la raíz: la
//! misma forma vale para proyectos locales y WSL.

/// Tipo de una entrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// Carpeta (o enlace a una carpeta).
    Dir,
    /// Archivo (o enlace a un archivo).
    File,
}

/// Una entrada de una carpeta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Nombre, sin ruta.
    pub name: String,
    /// Tipo.
    pub kind: EntryKind,
    /// Es un enlace simbólico.
    pub symlink: bool,
}

impl Entry {
    /// Entrada nueva sin enlace.
    pub fn new(name: impl Into<String>, kind: EntryKind) -> Self {
        Self {
            name: name.into(),
            kind,
            symlink: false,
        }
    }

    /// ¿Es una carpeta?
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Dir
    }
}

/// Tope defensivo de entradas por carpeta.
pub const MAX_ENTRIES: usize = 20_000;

/// Ordena como un explorador: carpetas primero, luego por nombre sin
/// distinguir mayúsculas. Quita `.`/`..`, duplicados y recorta al tope.
pub fn sort_entries(entries: &mut Vec<Entry>) {
    entries.retain(|entry| !entry.name.is_empty() && entry.name != "." && entry.name != "..");
    entries.sort_by(|left, right| {
        right
            .is_dir()
            .cmp(&left.is_dir())
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    entries.dedup_by(|a, b| a.name == b.name);
    entries.truncate(MAX_ENTRIES);
}

/// `parent/name` en forma relativa.
pub fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// Carpeta padre de una ruta relativa (`""` para la raíz).
pub fn parent_rel(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Último componente de una ruta relativa.
pub fn name_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, name)| name)
}

/// Profundidad de una ruta relativa (0 para hijos directos de la raíz).
pub fn depth_of(rel: &str) -> usize {
    rel.matches('/').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directories_first_then_case_insensitive() {
        let mut entries = vec![
            Entry::new("zeta.txt", EntryKind::File),
            Entry::new("src", EntryKind::Dir),
            Entry::new("Alfa.md", EntryKind::File),
            Entry::new(".", EntryKind::Dir),
            Entry::new("Docs", EntryKind::Dir),
            Entry::new("src", EntryKind::Dir),
        ];
        sort_entries(&mut entries);
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Docs", "src", "Alfa.md", "zeta.txt"]);
    }

    #[test]
    fn relative_path_helpers() {
        assert_eq!(join_rel("", "src"), "src");
        assert_eq!(join_rel("src", "main.rs"), "src/main.rs");
        assert_eq!(parent_rel("src/app/main.rs"), "src/app");
        assert_eq!(parent_rel("main.rs"), "");
        assert_eq!(name_of("src/app/main.rs"), "main.rs");
        assert_eq!(depth_of("src/app/main.rs"), 2);
        assert_eq!(depth_of("src"), 0);
    }
}
