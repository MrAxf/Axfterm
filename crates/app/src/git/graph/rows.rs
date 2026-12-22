//! Filas del grafo (puro): commits, archivos de los commits desplegados y
//! «Cargar más»; y la fecha relativa de cada commit.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use axf_git::{Commit, CommitFile};

/// Fila del grafo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    /// `commits[index]`.
    Commit(usize),
    /// Archivo `file` del commit `commit`.
    File { commit: usize, file: usize },
    /// Archivos del commit aún leyéndose.
    Loading(usize),
    /// Pedir más historial.
    LoadMore,
}

impl Item {
    /// Clave estable (cursor).
    pub(crate) fn key(self, commits: &[Commit]) -> String {
        let id = |index: usize| commits.get(index).map_or("", |commit| commit.id.as_str());
        match self {
            Self::Commit(index) => format!("c:{}", id(index)),
            Self::File { commit, file } => format!("f:{}:{file}", id(commit)),
            Self::Loading(index) => format!("l:{}", id(index)),
            Self::LoadMore => "more".to_owned(),
        }
    }

    /// Commit al que pertenece la fila.
    pub(crate) fn commit(self) -> Option<usize> {
        match self {
            Self::Commit(index) | Self::File { commit: index, .. } | Self::Loading(index) => {
                Some(index)
            }
            Self::LoadMore => None,
        }
    }
}

/// Filas de `commits`: los desplegados llevan debajo sus archivos (o una
/// fila de carga si aún no se leyeron); al final, «Cargar más» si `more`.
pub(crate) fn build(
    commits: &[Commit],
    expanded: &HashSet<String>,
    files: &HashMap<String, Vec<CommitFile>>,
    more: bool,
) -> Vec<Item> {
    let mut rows = Vec::with_capacity(commits.len() + 1);
    for (index, commit) in commits.iter().enumerate() {
        rows.push(Item::Commit(index));
        if !expanded.contains(&commit.id) {
            continue;
        }
        match files.get(&commit.id) {
            Some(list) => rows.extend((0..list.len()).map(|file| Item::File {
                commit: index,
                file,
            })),
            None => rows.push(Item::Loading(index)),
        }
    }
    if more {
        rows.push(Item::LoadMore);
    }
    rows
}

/// Segundos Unix de ahora.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// Tiempo transcurrido, corto («3 h»); `None` si es menos de un minuto.
fn elapsed(now: i64, then: i64) -> Option<String> {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    const WEEK: i64 = 7 * DAY;
    const MONTH: i64 = 30 * DAY;
    const YEAR: i64 = 365 * DAY;
    let elapsed = (now - then).max(0);
    let (amount, unit) = match elapsed {
        e if e < MINUTE => return None,
        e if e < HOUR => (e / MINUTE, "min"),
        e if e < DAY => (e / HOUR, "h"),
        e if e < WEEK => (e / DAY, if e / DAY == 1 { "día" } else { "días" }),
        e if e < MONTH => (e / WEEK, "sem"),
        e if e < YEAR => (e / MONTH, if e / MONTH == 1 { "mes" } else { "meses" }),
        e => (e / YEAR, if e / YEAR == 1 { "año" } else { "años" }),
    };
    Some(format!("{amount} {unit}"))
}

/// Fecha corta de una fila («3 h», «ahora»).
pub(crate) fn short_time(now: i64, then: i64) -> String {
    elapsed(now, then).unwrap_or_else(|| "ahora".to_owned())
}

/// Fecha relativa en español («hace 3 h»).
pub(crate) fn relative_time(now: i64, then: i64) -> String {
    elapsed(now, then).map_or_else(|| "ahora".to_owned(), |elapsed| format!("hace {elapsed}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::Change;

    fn commit(id: &str) -> Commit {
        Commit {
            id: id.into(),
            parents: Vec::new(),
            author: String::new(),
            time: 0,
            refs: Vec::new(),
            subject: String::new(),
        }
    }

    fn file(path: &str) -> CommitFile {
        CommitFile {
            path: path.into(),
            orig_path: None,
            change: Change::Modified,
        }
    }

    #[test]
    fn expanded_commits_list_their_files_or_a_loading_row() {
        let commits = [commit("a"), commit("b"), commit("c")];
        let expanded: HashSet<String> = ["a".to_owned(), "b".to_owned()].into();
        let files: HashMap<String, Vec<CommitFile>> =
            [("a".to_owned(), vec![file("x.rs"), file("y.rs")])].into();
        let rows = build(&commits, &expanded, &files, true);
        assert_eq!(
            rows,
            [
                Item::Commit(0),
                Item::File { commit: 0, file: 0 },
                Item::File { commit: 0, file: 1 },
                Item::Commit(1),
                Item::Loading(1),
                Item::Commit(2),
                Item::LoadMore,
            ]
        );
        assert_eq!(rows[1].key(&commits), "f:a:0");
        assert_eq!(rows[1].commit(), Some(0));
        assert_eq!(Item::LoadMore.commit(), None);
        assert!(!build(&commits, &HashSet::new(), &files, false).contains(&Item::LoadMore));
    }

    #[test]
    fn relative_times() {
        let now = 1_000_000_000;
        assert_eq!(relative_time(now, now - 10), "ahora");
        assert_eq!(relative_time(now, now - 5 * 60), "hace 5 min");
        assert_eq!(relative_time(now, now - 3 * 3600), "hace 3 h");
        assert_eq!(relative_time(now, now - 86_400), "hace 1 día");
        assert_eq!(relative_time(now, now - 3 * 86_400), "hace 3 días");
        assert_eq!(relative_time(now, now - 14 * 86_400), "hace 2 sem");
        assert_eq!(relative_time(now, now - 60 * 86_400), "hace 2 meses");
        assert_eq!(relative_time(now, now - 400 * 86_400), "hace 1 año");
        assert_eq!(short_time(now, now - 3 * 3600), "3 h");
        assert_eq!(short_time(now, now - 10), "ahora");
        // Relojes desfasados: nunca en el futuro.
        assert_eq!(relative_time(now, now + 100), "ahora");
    }
}
