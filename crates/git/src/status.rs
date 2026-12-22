//! `git status --porcelain=v2 -z --branch`: rama y archivos cambiados.
//!
//! Formato (con `-z` cada registro acaba en NUL y las rutas no se escapan):
//!
//! ```text
//! # branch.oid <sha> | (initial)
//! # branch.head <rama> | (detached)
//! # branch.upstream <upstream>
//! # branch.ab +<adelanto> -<retraso>
//! 1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <ruta>
//! 2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <ruta>\0<ruta original>
//! u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <ruta>
//! ? <ruta>
//! ```

use std::collections::{BTreeMap, BTreeSet};

use crate::Repo;
use crate::cli::{self, GitError};

/// Argv de la consulta.
pub const ARGS: &[&str] = &[
    "status",
    "--porcelain=v2",
    "-z",
    "--branch",
    // Los archivos de una carpeta nueva, uno a uno: agrupados en `gen/`
    // no se ven ni se pueden preparar por separado.
    "--untracked-files=all",
];

/// Cambio de un lado (índice o árbol de trabajo).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// Sin cambios (`.`).
    Unmodified,
    /// Modificado (`M`).
    Modified,
    /// Cambio de tipo (`T`).
    TypeChanged,
    /// Añadido (`A`).
    Added,
    /// Borrado (`D`).
    Deleted,
    /// Renombrado (`R`).
    Renamed,
    /// Copiado (`C`).
    Copied,
    /// Sin fusionar (`U`).
    Unmerged,
}

impl Change {
    pub(crate) fn from_char(c: char) -> Self {
        match c {
            'M' => Self::Modified,
            'T' => Self::TypeChanged,
            'A' => Self::Added,
            'D' => Self::Deleted,
            'R' => Self::Renamed,
            'C' => Self::Copied,
            'U' => Self::Unmerged,
            _ => Self::Unmodified,
        }
    }

    /// `true` si hay cambio.
    pub fn is_changed(self) -> bool {
        self != Self::Unmodified
    }
}

/// Tipo de registro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusKind {
    /// Cambio normal (`1`).
    Ordinary,
    /// Renombrado o copiado (`2`).
    Renamed,
    /// Conflicto (`u`).
    Unmerged,
    /// Sin seguimiento (`?`). Si acaba en `/` es otro repositorio dentro de
    /// este: git no mira sus archivos.
    Untracked,
}

/// Un archivo con cambios.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileStatus {
    /// Ruta relativa a la raíz del repo, con `/`.
    pub path: String,
    /// Ruta anterior de un renombrado.
    pub orig_path: Option<String>,
    /// Cambio preparado.
    pub index: Change,
    /// Cambio sin preparar.
    pub worktree: Change,
    /// Tipo de registro.
    pub kind: StatusKind,
    /// Es un submódulo (una carpeta con su propio historial).
    pub submodule: bool,
}

/// Grupo del panel, en orden de presentación.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Conflictos de fusión (lo más urgente va primero).
    Conflicts,
    /// Cambios en el índice.
    Staged,
    /// Cambios sin preparar, incluidos los archivos nuevos sin seguimiento.
    Changes,
}

impl Group {
    /// Todos, en orden.
    pub const ALL: [Self; 3] = [Self::Conflicts, Self::Staged, Self::Changes];

    /// Título del grupo.
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflicts => "Conflictos",
            Self::Staged => "Preparados",
            Self::Changes => "Cambios",
        }
    }

    /// Id estable (sesión y claves de fila).
    pub fn id(self) -> &'static str {
        match self {
            Self::Conflicts => "conflicts",
            Self::Staged => "staged",
            Self::Changes => "changes",
        }
    }
}

/// Decoración de un archivo: letra y color. El orden es la gravedad (una
/// carpeta muestra la de su hijo más grave).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Badge {
    /// Sin seguimiento.
    Untracked,
    /// Añadido.
    Added,
    /// Renombrado.
    Renamed,
    /// Modificado.
    Modified,
    /// Borrado.
    Deleted,
    /// En conflicto.
    Conflict,
}

impl Badge {
    /// Letra de la decoración.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Untracked => "U",
            Self::Added => "A",
            Self::Renamed => "R",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Conflict => "C",
        }
    }

    /// Descripción para tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Self::Untracked => "Sin seguimiento",
            Self::Added => "Añadido",
            Self::Renamed => "Renombrado",
            Self::Modified => "Modificado",
            Self::Deleted => "Borrado",
            Self::Conflict => "En conflicto",
        }
    }
}

impl FileStatus {
    /// Grupos en los que aparece (un archivo puede estar a la vez preparado
    /// y con cambios sin preparar).
    pub fn groups(&self) -> Vec<Group> {
        match self.kind {
            StatusKind::Unmerged => vec![Group::Conflicts],
            StatusKind::Untracked => vec![Group::Changes],
            StatusKind::Ordinary | StatusKind::Renamed => {
                let mut groups = Vec::with_capacity(2);
                if self.index.is_changed() {
                    groups.push(Group::Staged);
                }
                if self.worktree.is_changed() {
                    groups.push(Group::Changes);
                }
                groups
            }
        }
    }

    /// Cambio que se muestra en `group`.
    pub fn change_in(&self, group: Group) -> Change {
        if self.kind == StatusKind::Untracked {
            return Change::Added;
        }
        match group {
            Group::Staged => self.index,
            Group::Changes => self.worktree,
            Group::Conflicts => Change::Unmerged,
        }
    }

    /// Decoración del archivo en el explorador.
    pub fn badge(&self) -> Badge {
        match self.kind {
            StatusKind::Unmerged => Badge::Conflict,
            StatusKind::Untracked => Badge::Untracked,
            StatusKind::Ordinary | StatusKind::Renamed => {
                let change = if self.worktree.is_changed() {
                    self.worktree
                } else {
                    self.index
                };
                match change {
                    Change::Deleted => Badge::Deleted,
                    Change::Added | Change::Copied => Badge::Added,
                    Change::Renamed => Badge::Renamed,
                    _ => Badge::Modified,
                }
            }
        }
    }

    /// Otro repositorio dentro de este, sin seguimiento.
    pub fn is_nested_repo(&self) -> bool {
        self.kind == StatusKind::Untracked && self.path.ends_with('/')
    }

    /// Se puede descartar: ni `restore` ni `clean` tocan lo que hay dentro
    /// de un submódulo o de otro repositorio.
    pub fn can_discard(&self) -> bool {
        !self.submodule && !self.is_nested_repo()
    }

    /// Nombre del archivo (último componente).
    pub fn name(&self) -> &str {
        let path = self.path.trim_end_matches('/');
        path.rsplit('/').next().unwrap_or(path)
    }

    /// Carpeta que lo contiene (`""` en la raíz).
    pub fn dir(&self) -> &str {
        let path = self.path.trim_end_matches('/');
        path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
    }
}

/// Rama actual.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Branch {
    /// Nombre de la rama; `None` con HEAD separado.
    pub head: Option<String>,
    /// Commit de HEAD; `None` en un repo sin commits.
    pub oid: Option<String>,
    /// Upstream (`origin/main`), si tiene.
    pub upstream: Option<String>,
    /// Commits por delante del upstream.
    pub ahead: u32,
    /// Commits por detrás del upstream.
    pub behind: u32,
}

impl Branch {
    /// Texto corto: la rama o el commit abreviado.
    pub fn display(&self) -> String {
        match (&self.head, &self.oid) {
            (Some(head), _) => head.clone(),
            (None, Some(oid)) => format!("({})", oid.get(..7).unwrap_or(oid)),
            (None, None) => "(sin commits)".to_owned(),
        }
    }
}

/// Estado del repo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Rama.
    pub branch: Branch,
    /// Archivos con cambios, en el orden de git.
    pub files: Vec<FileStatus>,
}

impl Status {
    /// Decoraciones de archivos y carpetas (cada carpeta lleva la de su hijo
    /// más grave). Las rutas son relativas a la raíz del repo.
    pub fn decorations(&self) -> Decorations {
        let mut decorations = Decorations::default();
        for file in &self.files {
            let badge = file.badge();
            let path = file.path.trim_end_matches('/');
            if file.path.ends_with('/') {
                decorations.untracked_dirs.insert(path.to_owned());
            }
            decorations.raise(path, badge);
            decorations.changed.insert(path.to_owned(), badge);
            let mut dir = path;
            while let Some((parent, _)) = dir.rsplit_once('/') {
                decorations.raise(parent, badge);
                dir = parent;
            }
            decorations.raise("", badge);
        }
        decorations
    }
}

/// Decoraciones por ruta relativa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decorations {
    badges: BTreeMap<String, Badge>,
    /// Repositorios anidados sin seguimiento: todo lo de dentro lo está.
    untracked_dirs: BTreeSet<String>,
    /// Entradas que git lista (archivos, o repositorios anidados) con su
    /// decoración, sin las carpetas que las contienen.
    changed: BTreeMap<String, Badge>,
}

/// Recuento de cambios bajo una carpeta, por decoración.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSummary {
    /// Entradas con cambios por decoración, de la más grave a la menos.
    pub by_badge: Vec<(Badge, usize)>,
}

impl ChangeSummary {
    /// Total de entradas con cambios.
    pub fn total(&self) -> usize {
        self.by_badge.iter().map(|(_, count)| count).sum()
    }

    /// Decoración más grave.
    pub fn worst(&self) -> Option<Badge> {
        self.by_badge.first().map(|(badge, _)| *badge)
    }
}

impl Decorations {
    fn raise(&mut self, path: &str, badge: Badge) {
        let entry = self.badges.entry(path.to_owned()).or_insert(badge);
        *entry = (*entry).max(badge);
    }

    /// Decoración de `rel` (archivo o carpeta).
    pub fn get(&self, rel: &str) -> Option<Badge> {
        if let Some(badge) = self.badges.get(rel) {
            return Some(*badge);
        }
        let mut dir = rel;
        while let Some((parent, _)) = dir.rsplit_once('/') {
            if self.untracked_dirs.contains(parent) {
                return Some(Badge::Untracked);
            }
            dir = parent;
        }
        None
    }

    /// `true` si no hay nada que decorar.
    pub fn is_empty(&self) -> bool {
        self.badges.is_empty()
    }

    /// Entradas que git lista, en orden de ruta, y si son repositorios
    /// anidados.
    pub fn changed(&self) -> impl Iterator<Item = (&str, Badge, bool)> + '_ {
        self.changed.iter().map(|(path, badge)| {
            (
                path.as_str(),
                *badge,
                self.untracked_dirs.contains(path.as_str()),
            )
        })
    }

    /// Número de entradas que git lista.
    pub fn changed_count(&self) -> usize {
        self.changed.len()
    }

    /// Cambios dentro de la carpeta `dir` (`""` es la raíz).
    pub fn summary(&self, dir: &str) -> ChangeSummary {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut counts: BTreeMap<Badge, usize> = BTreeMap::new();
        for (_, badge) in self
            .changed
            .range(prefix.clone()..)
            .take_while(|(path, _)| path.starts_with(&prefix))
        {
            *counts.entry(*badge).or_default() += 1;
        }
        ChangeSummary {
            by_badge: counts.into_iter().rev().collect(),
        }
    }

    /// Decoraciones con las rutas desplazadas a otra raíz: `prefix` es la
    /// carpeta del proyecto dentro del repo (`""` si coinciden). Lo que cae
    /// fuera del proyecto se descarta.
    pub fn rebase(&self, prefix: &str) -> Self {
        if prefix.is_empty() {
            return self.clone();
        }
        let strip = |path: &str| -> Option<String> {
            if path == prefix {
                Some(String::new())
            } else {
                path.strip_prefix(prefix)?
                    .strip_prefix('/')
                    .map(str::to_owned)
            }
        };
        Self {
            badges: self
                .badges
                .iter()
                .filter_map(|(path, badge)| Some((strip(path)?, *badge)))
                .collect(),
            untracked_dirs: self
                .untracked_dirs
                .iter()
                .filter_map(|path| strip(path))
                .collect(),
            changed: self
                .changed
                .iter()
                .filter_map(|(path, badge)| Some((strip(path)?, *badge)))
                .filter(|(path, _)| !path.is_empty())
                .collect(),
        }
    }
}

/// Lee el estado del repo.
pub fn read(repo: &Repo, timeout: std::time::Duration) -> Result<Status, GitError> {
    let bytes = cli::run(repo, ARGS, timeout)?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

/// Parsea la salida de [`ARGS`]. Los registros que no entiende se ignoran.
pub fn parse(output: &str) -> Status {
    let mut status = Status::default();
    let mut records = output.split('\0').filter(|record| !record.is_empty());
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            parse_header(header, &mut status.branch);
            continue;
        }
        let Some((tag, rest)) = record.split_once(' ') else {
            continue;
        };
        let file = match tag {
            "1" => ordinary(rest),
            "2" => renamed(rest).map(|mut file| {
                file.orig_path = records.next().map(str::to_owned);
                file
            }),
            "u" => unmerged(rest),
            "?" => Some(FileStatus {
                path: rest.to_owned(),
                orig_path: None,
                index: Change::Unmodified,
                worktree: Change::Unmodified,
                kind: StatusKind::Untracked,
                submodule: false,
            }),
            _ => None,
        };
        status.files.extend(file);
    }
    status
}

fn parse_header(header: &str, branch: &mut Branch) {
    let Some((key, value)) = header.split_once(' ') else {
        return;
    };
    match key {
        "branch.oid" => branch.oid = (value != "(initial)").then(|| value.to_owned()),
        "branch.head" => branch.head = (value != "(detached)").then(|| value.to_owned()),
        "branch.upstream" => branch.upstream = Some(value.to_owned()),
        "branch.ab" => {
            for part in value.split(' ') {
                if let Some(ahead) = part.strip_prefix('+') {
                    branch.ahead = ahead.parse().unwrap_or(0);
                } else if let Some(behind) = part.strip_prefix('-') {
                    branch.behind = behind.parse().unwrap_or(0);
                }
            }
        }
        _ => {}
    }
}

/// `XY` → (índice, árbol de trabajo).
fn xy(field: &str) -> Option<(Change, Change)> {
    let mut chars = field.chars();
    let x = chars.next()?;
    let y = chars.next()?;
    Some((Change::from_char(x), Change::from_char(y)))
}

/// `<sub>`: `N...` en un archivo, `S<c><m><u>` en un submódulo.
fn is_submodule(field: &str) -> bool {
    field.starts_with('S')
}

/// `<XY> <sub> <mH> <mI> <mW> <hH> <hI> <ruta>`.
fn ordinary(rest: &str) -> Option<FileStatus> {
    let fields: Vec<&str> = rest.splitn(8, ' ').collect();
    let [xy_field, .., path] = fields.as_slice() else {
        return None;
    };
    if fields.len() != 8 {
        return None;
    }
    let (index, worktree) = xy(xy_field)?;
    Some(FileStatus {
        path: (*path).to_owned(),
        orig_path: None,
        index,
        worktree,
        kind: StatusKind::Ordinary,
        submodule: is_submodule(fields[1]),
    })
}

/// `<XY> <sub> <mH> <mI> <mW> <hH> <hI> <score> <ruta>`.
fn renamed(rest: &str) -> Option<FileStatus> {
    let fields: Vec<&str> = rest.splitn(9, ' ').collect();
    let [xy_field, .., path] = fields.as_slice() else {
        return None;
    };
    if fields.len() != 9 {
        return None;
    }
    let (index, worktree) = xy(xy_field)?;
    Some(FileStatus {
        path: (*path).to_owned(),
        orig_path: None,
        index,
        worktree,
        kind: StatusKind::Renamed,
        submodule: is_submodule(fields[1]),
    })
}

/// `<XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <ruta>`.
fn unmerged(rest: &str) -> Option<FileStatus> {
    let fields: Vec<&str> = rest.splitn(10, ' ').collect();
    let [xy_field, .., path] = fields.as_slice() else {
        return None;
    };
    if fields.len() != 10 {
        return None;
    }
    let (index, worktree) = xy(xy_field)?;
    Some(FileStatus {
        path: (*path).to_owned(),
        orig_path: None,
        index,
        worktree,
        kind: StatusKind::Unmerged,
        submodule: is_submodule(fields[1]),
    })
}

#[cfg(test)]
mod tests;
