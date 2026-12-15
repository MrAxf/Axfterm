//! Filas de la sección Git: cabeceras de grupo, carpetas (en la vista en
//! árbol) y archivos, en orden de presentación. Puro: se testea sin GPUI.
//!
//! En árbol, cada grupo agrupa sus archivos por carpeta: carpetas primero y
//! después archivos, sin distinguir mayúsculas, y las cadenas de carpetas
//! con una sola subcarpeta se fusionan (`src/app/git`), como en VS Code.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use axf_git::{FileStatus, Group, Status};

/// Una fila de la lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// Cabecera plegable de un grupo.
    Group {
        group: Group,
        count: usize,
        expanded: bool,
    },
    /// Carpeta `dirs[dir]` dentro de `group` (solo en árbol).
    Dir {
        group: Group,
        dir: usize,
        depth: u16,
        /// Archivos bajo la carpeta.
        count: usize,
        expanded: bool,
    },
    /// Archivo de `status.files[index]` dentro de `group`.
    File {
        group: Group,
        index: usize,
        /// Sangría: 1 bajo el grupo, más por cada carpeta en árbol.
        depth: u16,
    },
}

/// Carpeta de la vista en árbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DirEntry {
    /// Ruta relativa al repo, sin `/` final.
    pub(crate) path: String,
    /// Texto de la fila: el nombre o varios tramos fusionados (`app/git`).
    pub(crate) label: String,
}

/// Filas y la tabla de carpetas a la que apuntan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowSet {
    pub(crate) rows: Vec<Row>,
    pub(crate) dirs: Vec<DirEntry>,
}

impl Row {
    /// Grupo de la fila.
    pub(crate) fn group(&self) -> Group {
        match self {
            Self::Group { group, .. } | Self::Dir { group, .. } | Self::File { group, .. } => {
                *group
            }
        }
    }

    /// Clave estable (cursor y filas ocupadas).
    pub(crate) fn key(&self, status: &Status, dirs: &[DirEntry]) -> String {
        match self {
            Self::Group { group, .. } => format!("g:{}", group.id()),
            Self::Dir { group, dir, .. } => {
                dir_key(*group, dirs.get(*dir).map_or("", |dir| dir.path.as_str()))
            }
            Self::File { group, index, .. } => {
                let path = status
                    .files
                    .get(*index)
                    .map_or("", |file| file.path.as_str());
                file_key(*group, path)
            }
        }
    }
}

/// Clave de una carpeta en un grupo.
pub(crate) fn dir_key(group: Group, path: &str) -> String {
    format!("d:{}:{path}", group.id())
}

/// Carpeta padre de una ruta (`""` en la raíz). Las carpetas enteras sin
/// seguimiento (`gen/`) cuentan como hojas.
pub(crate) fn parent_dir(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit_once('/')
        .map_or("", |(dir, _)| dir)
}

/// Clave de un archivo en un grupo.
pub(crate) fn file_key(group: Group, path: &str) -> String {
    format!("f:{}:{path}", group.id())
}

/// Filtro de rutas (las que tocó un agente).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathFilter {
    /// Rutas relativas al repo.
    pub(crate) paths: BTreeSet<String>,
    /// Texto del chip («Claude Code»).
    pub(crate) label: String,
}

impl PathFilter {
    fn allows(&self, file: &FileStatus) -> bool {
        self.paths.contains(file.path.trim_end_matches('/'))
            || file
                .orig_path
                .as_ref()
                .is_some_and(|orig| self.paths.contains(orig))
            || (file.path.ends_with('/')
                && self
                    .paths
                    .iter()
                    .any(|path| path.starts_with(file.path.as_str())))
    }
}

/// Carpetas plegadas en árbol: `(grupo, ruta)`.
pub(crate) type CollapsedDirs = HashSet<(Group, String)>;

/// Construye las filas, en lista o en árbol.
pub(crate) fn build(
    status: &Status,
    collapsed: &HashSet<Group>,
    collapsed_dirs: &CollapsedDirs,
    filter: Option<&PathFilter>,
    tree: bool,
) -> RowSet {
    let mut set = RowSet::default();
    for group in Group::ALL {
        let files: Vec<usize> = status
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.groups().contains(&group))
            .filter(|(_, file)| filter.is_none_or(|filter| filter.allows(file)))
            .map(|(index, _)| index)
            .collect();
        if files.is_empty() {
            continue;
        }
        let expanded = !collapsed.contains(&group);
        set.rows.push(Row::Group {
            group,
            count: files.len(),
            expanded,
        });
        if !expanded {
            continue;
        }
        if tree {
            let mut root = Node::default();
            for index in files {
                root.insert(&status.files[index].path, index);
            }
            root.emit(status, group, "", 1, collapsed_dirs, &mut set);
        } else {
            set.rows.extend(files.into_iter().map(|index| Row::File {
                group,
                index,
                depth: 1,
            }));
        }
    }
    set
}

/// Carpeta del árbol en construcción.
#[derive(Debug, Default)]
struct Node {
    dirs: BTreeMap<String, Node>,
    files: Vec<usize>,
}

impl Node {
    fn insert(&mut self, path: &str, index: usize) {
        let dir = parent_dir(path);
        let mut node = self;
        for part in dir.split('/').filter(|part| !part.is_empty()) {
            node = node.dirs.entry(part.to_owned()).or_default();
        }
        node.files.push(index);
    }

    fn count(&self) -> usize {
        self.files.len() + self.dirs.values().map(Node::count).sum::<usize>()
    }

    fn emit(
        &self,
        status: &Status,
        group: Group,
        prefix: &str,
        depth: u16,
        collapsed_dirs: &CollapsedDirs,
        set: &mut RowSet,
    ) {
        let mut dirs: Vec<(&String, &Node)> = self.dirs.iter().collect();
        dirs.sort_by_key(|(name, _)| name.to_lowercase());
        for (name, child) in dirs {
            // Fusiona las cadenas de una sola subcarpeta sin archivos.
            let mut label = name.clone();
            let mut node = child;
            while node.files.is_empty() && node.dirs.len() == 1 {
                let Some((next_name, next)) = node.dirs.iter().next() else {
                    break;
                };
                label = format!("{label}/{next_name}");
                node = next;
            }
            let path = if prefix.is_empty() {
                label.clone()
            } else {
                format!("{prefix}/{label}")
            };
            let expanded = !collapsed_dirs.contains(&(group, path.clone()));
            set.rows.push(Row::Dir {
                group,
                dir: set.dirs.len(),
                depth,
                count: node.count(),
                expanded,
            });
            set.dirs.push(DirEntry {
                path: path.clone(),
                label,
            });
            if expanded {
                node.emit(status, group, &path, depth + 1, collapsed_dirs, set);
            }
        }
        let mut files = self.files.clone();
        files.sort_by_key(|index| status.files[*index].name().to_lowercase());
        set.rows.extend(files.into_iter().map(|index| Row::File {
            group,
            index,
            depth,
        }));
    }
}

/// Archivos de un grupo bajo la carpeta `dir` (para las acciones de
/// carpeta).
pub(crate) fn files_under<'a>(
    status: &'a Status,
    group: Group,
    dir: &'a str,
    filter: Option<&'a PathFilter>,
) -> impl Iterator<Item = &'a FileStatus> + 'a {
    files_in(status, group, filter).filter(move |file| {
        file.path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// Archivos de un grupo (para las acciones de cabecera).
pub(crate) fn files_in<'a>(
    status: &'a Status,
    group: Group,
    filter: Option<&'a PathFilter>,
) -> impl Iterator<Item = &'a FileStatus> + 'a {
    status
        .files
        .iter()
        .filter(move |file| file.groups().contains(&group))
        .filter(move |file| filter.is_none_or(|filter| filter.allows(file)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::status::parse;

    const STATUS: &str = concat!(
        "# branch.oid abc\0# branch.head main\0",
        "1 MM N... 100644 100644 100644 a b src/a.rs\0",
        "1 .M N... 100644 100644 100644 a b src/b.rs\0",
        "u UU N... 100644 100644 100644 100644 a b c Cargo.lock\0",
        "? nuevo.txt\0",
        "? gen/\0",
    );

    #[test]
    fn groups_in_order_with_counts() {
        let status = parse(STATUS);
        let rows = build(&status, &HashSet::new(), &CollapsedDirs::new(), None, false).rows;
        let groups: Vec<(Group, usize)> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Group { group, count, .. } => Some((*group, *count)),
                Row::Dir { .. } | Row::File { .. } => None,
            })
            .collect();
        assert_eq!(
            groups,
            [
                (Group::Conflicts, 1),
                (Group::Staged, 1),
                (Group::Changes, 2),
                (Group::Untracked, 2)
            ]
        );
        assert_eq!(rows.len(), 4 + 6);
    }

    #[test]
    fn collapsed_groups_hide_their_files() {
        let status = parse(STATUS);
        let collapsed = HashSet::from([Group::Changes]);
        let rows = build(&status, &collapsed, &CollapsedDirs::new(), None, false).rows;
        assert!(rows.contains(&Row::Group {
            group: Group::Changes,
            count: 2,
            expanded: false
        }));
        assert!(!rows.iter().any(|row| matches!(
            row,
            Row::File {
                group: Group::Changes,
                ..
            }
        )));
    }

    #[test]
    fn filter_keeps_agent_paths_and_untracked_dirs() {
        let status = parse(STATUS);
        let filter = PathFilter {
            paths: BTreeSet::from(["src/b.rs".to_owned(), "gen/out.rs".to_owned()]),
            label: "Claude Code".into(),
        };
        let rows = build(
            &status,
            &HashSet::new(),
            &CollapsedDirs::new(),
            Some(&filter),
            false,
        )
        .rows;
        let keys: Vec<String> = rows.iter().map(|row| row.key(&status, &[])).collect();
        assert_eq!(
            keys,
            [
                "g:changes",
                "f:changes:src/b.rs",
                "g:untracked",
                "f:untracked:gen/"
            ]
        );
    }

    const TREE: &str = concat!(
        "# branch.oid abc\0# branch.head main\0",
        "1 .M N... 100644 100644 100644 a b crates/app/src/git/mod.rs\0",
        "1 .M N... 100644 100644 100644 a b crates/app/src/git/Render.rs\0",
        "1 .M N... 100644 100644 100644 a b crates/app/src/main.rs\0",
        "1 .M N... 100644 100644 100644 a b crates/ui/lib.rs\0",
        "1 .M N... 100644 100644 100644 a b README.md\0",
        "? gen/\0",
    );

    fn tree_keys(collapsed_dirs: &CollapsedDirs, filter: Option<&PathFilter>) -> Vec<String> {
        let status = parse(TREE);
        let set = build(&status, &HashSet::new(), collapsed_dirs, filter, true);
        set.rows
            .iter()
            .map(|row| {
                let depth = match row {
                    Row::Group { .. } => 0,
                    Row::Dir { depth, .. } | Row::File { depth, .. } => *depth,
                };
                format!("{depth} {}", row.key(&status, &set.dirs))
            })
            .collect()
    }

    #[test]
    fn tree_compacts_single_child_dirs_and_sorts_dirs_first() {
        assert_eq!(
            tree_keys(&CollapsedDirs::new(), None),
            [
                "0 g:changes",
                "1 d:changes:crates",
                "2 d:changes:crates/app/src",
                "3 d:changes:crates/app/src/git",
                "4 f:changes:crates/app/src/git/mod.rs",
                "4 f:changes:crates/app/src/git/Render.rs",
                "3 f:changes:crates/app/src/main.rs",
                "2 d:changes:crates/ui",
                "3 f:changes:crates/ui/lib.rs",
                "1 f:changes:README.md",
                "0 g:untracked",
                "1 f:untracked:gen/",
            ]
        );
        let status = parse(TREE);
        let set = build(&status, &HashSet::new(), &CollapsedDirs::new(), None, true);
        assert_eq!(set.dirs[1].label, "app/src");
        assert!(set.rows.contains(&Row::Dir {
            group: Group::Changes,
            dir: 0,
            depth: 1,
            count: 4,
            expanded: true,
        }));
    }

    #[test]
    fn collapsed_dirs_hide_their_subtree() {
        let collapsed = CollapsedDirs::from([(Group::Changes, "crates/app/src".to_owned())]);
        let keys = tree_keys(&collapsed, None);
        assert!(keys.contains(&"2 d:changes:crates/app/src".to_owned()));
        assert!(!keys.iter().any(|key| key.contains("git/mod.rs")));
        assert!(keys.contains(&"3 f:changes:crates/ui/lib.rs".to_owned()));
    }

    #[test]
    fn filter_prunes_empty_dirs() {
        let filter = PathFilter {
            paths: BTreeSet::from(["crates/ui/lib.rs".to_owned()]),
            label: "agente".into(),
        };
        assert_eq!(
            tree_keys(&CollapsedDirs::new(), Some(&filter)),
            [
                "0 g:changes",
                "1 d:changes:crates/ui",
                "2 f:changes:crates/ui/lib.rs"
            ]
        );
    }

    #[test]
    fn files_under_a_dir() {
        let status = parse(TREE);
        let paths: Vec<&str> = files_under(&status, Group::Changes, "crates/app", None)
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(paths.len(), 3);
        assert_eq!(parent_dir("gen/"), "");
        assert_eq!(parent_dir("a/b/c.rs"), "a/b");
    }
}
