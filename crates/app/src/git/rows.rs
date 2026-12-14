//! Filas de la sección Git: cabeceras de grupo y archivos, en orden de
//! presentación. Puro: se testea sin GPUI.

use std::collections::{BTreeSet, HashSet};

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
    /// Archivo de `status.files[index]` dentro de `group`.
    File { group: Group, index: usize },
}

impl Row {
    /// Clave estable (cursor y filas ocupadas).
    pub(crate) fn key(&self, status: &Status) -> String {
        match self {
            Self::Group { group, .. } => format!("g:{}", group.id()),
            Self::File { group, index } => {
                let path = status
                    .files
                    .get(*index)
                    .map_or("", |file| file.path.as_str());
                file_key(*group, path)
            }
        }
    }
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

/// Construye las filas.
pub(crate) fn build(
    status: &Status,
    collapsed: &HashSet<Group>,
    filter: Option<&PathFilter>,
) -> Vec<Row> {
    let mut rows = Vec::new();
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
        rows.push(Row::Group {
            group,
            count: files.len(),
            expanded,
        });
        if expanded {
            rows.extend(files.into_iter().map(|index| Row::File { group, index }));
        }
    }
    rows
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
        let rows = build(&status, &HashSet::new(), None);
        let groups: Vec<(Group, usize)> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Group { group, count, .. } => Some((*group, *count)),
                Row::File { .. } => None,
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
        let rows = build(&status, &collapsed, None);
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
        let rows = build(&status, &HashSet::new(), Some(&filter));
        let keys: Vec<String> = rows.iter().map(|row| row.key(&status)).collect();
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
}
