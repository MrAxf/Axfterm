//! Modelo puro del árbol del explorador: carpetas cargadas, desplegadas y
//! filas visibles; y el árbol «virtual» del filtro y de «Cambios», que se
//! arma con una lista de rutas (sus carpetas padre incluidas, todo
//! desplegado).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axf_files::{Entry, EntryKind, join_rel, name_of, parent_rel, sort_entries};

/// Estado de carga de una carpeta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DirState {
    /// Leyendo por primera vez.
    Loading,
    /// Contenido leído.
    Ready(Vec<Entry>),
    /// No se pudo leer.
    Failed(String),
}

/// Qué pinta una fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// Carpeta, desplegada o no.
    Dir {
        /// Desplegada.
        expanded: bool,
    },
    /// Archivo.
    File,
    /// Marcador «Cargando…» bajo una carpeta desplegada.
    Loading,
    /// Error al leer la carpeta padre.
    Error(String),
}

/// Fila visible del árbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    /// Ruta relativa (para marcadores, la de su carpeta padre).
    pub(crate) rel: String,
    /// Nombre visible.
    pub(crate) name: String,
    /// Nivel de sangría (0 = hijos de la raíz).
    pub(crate) depth: usize,
    /// Tipo de fila.
    pub(crate) kind: RowKind,
    /// Es un enlace simbólico.
    pub(crate) symlink: bool,
}

impl Row {
    /// ¿Es un archivo o carpeta real (no un marcador)?
    pub(crate) fn is_entry(&self) -> bool {
        matches!(self.kind, RowKind::Dir { .. } | RowKind::File)
    }

    /// ¿Es una carpeta?
    pub(crate) fn is_dir(&self) -> bool {
        matches!(self.kind, RowKind::Dir { .. })
    }
}

/// Árbol de un proyecto.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    dirs: HashMap<String, DirState>,
    expanded: BTreeSet<String>,
}

impl Tree {
    /// Árbol vacío con unas carpetas desplegadas (restauradas de la sesión).
    pub(crate) fn with_expanded(expanded: BTreeSet<String>) -> Self {
        Self {
            dirs: HashMap::new(),
            expanded,
        }
    }

    /// Estado de una carpeta.
    pub(crate) fn dir(&self, rel: &str) -> Option<&DirState> {
        self.dirs.get(rel)
    }

    /// Guarda el resultado de leer una carpeta.
    pub(crate) fn set_dir(&mut self, rel: String, state: DirState) {
        self.dirs.insert(rel, state);
    }

    /// Marca una carpeta como «cargando» si aún no tiene contenido. Devuelve
    /// `true` si hay que leerla.
    pub(crate) fn begin_load(&mut self, rel: &str) -> bool {
        match self.dirs.get(rel) {
            Some(DirState::Ready(_)) | Some(DirState::Loading) => false,
            Some(DirState::Failed(_)) | None => {
                self.dirs.insert(rel.to_owned(), DirState::Loading);
                true
            }
        }
    }

    /// Carpetas leídas (para refrescar).
    pub(crate) fn loaded_dirs(&self) -> Vec<String> {
        self.dirs.keys().cloned().collect()
    }

    /// Carpetas desplegadas.
    pub(crate) fn expanded(&self) -> &BTreeSet<String> {
        &self.expanded
    }

    /// ¿Está desplegada?
    pub(crate) fn is_expanded(&self, rel: &str) -> bool {
        self.expanded.contains(rel)
    }

    /// Despliega o pliega. Devuelve `true` si cambió.
    pub(crate) fn set_expanded(&mut self, rel: &str, expanded: bool) -> bool {
        if expanded {
            self.expanded.insert(rel.to_owned())
        } else {
            self.expanded.remove(rel)
        }
    }

    /// Pliega todo.
    pub(crate) fn collapse_all(&mut self) -> bool {
        let changed = !self.expanded.is_empty();
        self.expanded.clear();
        changed
    }

    /// Despliega los antecesores de `rel` para que sea visible. Devuelve las
    /// carpetas que hay que cargar.
    pub(crate) fn reveal(&mut self, rel: &str) -> Vec<String> {
        let mut dirs = Vec::new();
        let mut current = parent_rel(rel);
        while !current.is_empty() {
            dirs.push(current.to_owned());
            current = parent_rel(current);
        }
        dirs.reverse();
        for dir in &dirs {
            self.expanded.insert(dir.clone());
        }
        dirs
    }

    /// Filas visibles en orden.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.push_children("", 0, &mut rows);
        rows
    }

    fn push_children(&self, dir: &str, depth: usize, rows: &mut Vec<Row>) {
        let entries = match self.dirs.get(dir) {
            Some(DirState::Ready(entries)) => entries,
            Some(DirState::Loading) | None => {
                if !dir.is_empty() {
                    rows.push(marker(dir, depth, RowKind::Loading));
                }
                return;
            }
            Some(DirState::Failed(error)) => {
                if !dir.is_empty() {
                    rows.push(marker(dir, depth, RowKind::Error(error.clone())));
                }
                return;
            }
        };
        for entry in entries {
            let rel = join_rel(dir, &entry.name);
            let expanded = entry.kind == EntryKind::Dir && self.expanded.contains(&rel);
            rows.push(Row {
                rel: rel.clone(),
                name: entry.name.clone(),
                depth,
                kind: match entry.kind {
                    EntryKind::Dir => RowKind::Dir { expanded },
                    EntryKind::File => RowKind::File,
                },
                symlink: entry.symlink,
            });
            if expanded {
                self.push_children(&rel, depth + 1, rows);
            }
        }
    }
}

/// Filas de un árbol armado con `paths` (ruta relativa y si es carpeta):
/// añade las carpetas que las contienen y lo despliega todo. Una carpeta
/// sin hijos en la lista queda plegada.
pub(crate) fn virtual_rows<'a>(paths: impl IntoIterator<Item = (&'a str, bool)>) -> Vec<Row> {
    let mut children: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut add = |rel: &str, is_dir: bool, children: &mut BTreeMap<String, Vec<Entry>>| {
        if rel.is_empty() || !seen.insert(rel.to_owned()) {
            return false;
        }
        let kind = if is_dir {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        children
            .entry(parent_rel(rel).to_owned())
            .or_default()
            .push(Entry::new(name_of(rel), kind));
        true
    };
    for (rel, is_dir) in paths {
        let rel = rel.trim_matches('/');
        add(rel, is_dir, &mut children);
        let mut dir = parent_rel(rel);
        while !dir.is_empty() && add(dir, true, &mut children) {
            dir = parent_rel(dir);
        }
    }
    for entries in children.values_mut() {
        sort_entries(entries);
    }
    let mut rows = Vec::new();
    push_virtual(&children, "", 0, &mut rows);
    rows
}

fn push_virtual(
    children: &BTreeMap<String, Vec<Entry>>,
    dir: &str,
    depth: usize,
    rows: &mut Vec<Row>,
) {
    let Some(entries) = children.get(dir) else {
        return;
    };
    for entry in entries {
        let rel = join_rel(dir, &entry.name);
        let has_children = entry.is_dir() && children.contains_key(&rel);
        rows.push(Row {
            rel: rel.clone(),
            name: entry.name.clone(),
            depth,
            kind: match entry.kind {
                EntryKind::Dir => RowKind::Dir {
                    expanded: has_children,
                },
                EntryKind::File => RowKind::File,
            },
            symlink: false,
        });
        if has_children {
            push_virtual(children, &rel, depth + 1, rows);
        }
    }
}

fn marker(dir: &str, depth: usize, kind: RowKind) -> Row {
    Row {
        rel: dir.to_owned(),
        name: String::new(),
        depth,
        kind,
        symlink: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> Entry {
        Entry::new(name, EntryKind::Dir)
    }

    fn file(name: &str) -> Entry {
        Entry::new(name, EntryKind::File)
    }

    fn summary(tree: &Tree) -> Vec<String> {
        tree.rows()
            .iter()
            .map(|row| {
                let mark = match &row.kind {
                    RowKind::Dir { expanded: true } => "v ",
                    RowKind::Dir { expanded: false } => "> ",
                    RowKind::File => "",
                    RowKind::Loading => "…",
                    RowKind::Error(_) => "!",
                };
                format!("{}{mark}{}", "  ".repeat(row.depth), row.name)
            })
            .collect()
    }

    #[test]
    fn rows_follow_expansion_and_loading() {
        let mut tree = Tree::default();
        assert!(tree.rows().is_empty());
        tree.set_dir(
            "".into(),
            DirState::Ready(vec![dir("src"), file("Cargo.toml")]),
        );
        assert_eq!(summary(&tree), ["> src", "Cargo.toml"]);

        tree.set_expanded("src", true);
        assert!(tree.begin_load("src"));
        assert!(!tree.begin_load("src"));
        assert_eq!(summary(&tree), ["v src", "  …", "Cargo.toml"]);

        tree.set_dir(
            "src".into(),
            DirState::Ready(vec![dir("app"), file("main.rs")]),
        );
        assert_eq!(
            summary(&tree),
            ["v src", "  > app", "  main.rs", "Cargo.toml"]
        );

        tree.set_expanded("src/app", true);
        tree.set_dir("src/app".into(), DirState::Failed("sin permiso".into()));
        assert_eq!(
            summary(&tree),
            ["v src", "  v app", "    !", "  main.rs", "Cargo.toml"]
        );
        assert!(tree.begin_load("src/app"), "un error se reintenta");

        assert!(tree.collapse_all());
        assert_eq!(summary(&tree), ["> src", "Cargo.toml"]);
    }

    #[test]
    fn virtual_rows_add_parents_sort_and_expand() {
        let rows = virtual_rows([
            ("src/render/mod.rs", false),
            ("README.md", false),
            ("src/Render.rs", false),
            ("docs/render", true),
        ]);
        let summary: Vec<String> = rows
            .iter()
            .map(|row| {
                let mark = match row.kind {
                    RowKind::Dir { expanded: true } => "v ",
                    RowKind::Dir { expanded: false } => "> ",
                    _ => "",
                };
                format!("{}{mark}{}", "  ".repeat(row.depth), row.name)
            })
            .collect();
        assert_eq!(
            summary,
            [
                "v docs",
                "  > render",
                "v src",
                "  v render",
                "    mod.rs",
                "  Render.rs",
                "README.md",
            ]
        );
        assert_eq!(rows[3].rel, "src/render");
        assert!(virtual_rows(std::iter::empty()).is_empty());
    }

    #[test]
    fn reveal_expands_every_ancestor() {
        let mut tree = Tree::default();
        assert_eq!(tree.reveal("a/b/c.txt"), ["a", "a/b"]);
        assert!(tree.is_expanded("a") && tree.is_expanded("a/b"));
        assert!(tree.reveal("raiz.txt").is_empty());
    }
}
