//! Historial para el grafo: `git log` con padres y refs, y los archivos que
//! cambió cada commit (`git diff-tree --name-status`).

use std::time::Duration;

use crate::status::Change;
use crate::{GitError, Repo};

/// Separador de campos en el formato de `git log` (`%x1f`).
const FIELD: char = '\u{1f}';

/// Formato de cada commit: hash, padres, autor, fecha, refs y asunto.
const FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s";

/// Commits que se piden de cada vez.
pub const PAGE: usize = 200;

/// Qué ramas entran en el grafo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LogScope {
    /// `HEAD` y su upstream, si tiene.
    #[default]
    Auto,
    /// Todas las ramas, remotas y tags (`--all`).
    All,
}

/// Tipo de una ref decorada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefKind {
    /// La rama actual (`HEAD -> main`) o `HEAD` suelto.
    Head,
    /// Rama local.
    Branch,
    /// Rama remota (`origin/main`).
    Remote,
    /// Tag.
    Tag,
}

/// Ref que apunta a un commit.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
}

/// Commit del historial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Segundos Unix de la fecha de autor.
    pub time: i64,
    pub refs: Vec<RefLabel>,
    pub subject: String,
}

impl Commit {
    /// Hash abreviado (7 caracteres).
    pub fn short(&self) -> &str {
        self.id.get(..7).unwrap_or(&self.id)
    }

    /// `true` si `HEAD` apunta aquí.
    pub fn is_head(&self) -> bool {
        self.refs.iter().any(|label| label.kind == RefKind::Head)
    }
}

/// Archivo cambiado en un commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitFile {
    pub path: String,
    /// Ruta anterior de un renombrado o copia.
    pub orig_path: Option<String>,
    pub change: Change,
}

impl CommitFile {
    /// Nombre del archivo.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// Carpeta del archivo (vacía en la raíz).
    pub fn dir(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(dir, _)| dir)
    }
}

/// Argumentos de `git log` para `scope`, como mucho `limit` commits.
/// `upstream` es el upstream de la rama actual (solo cuenta en `Auto`).
pub fn log_args(scope: &LogScope, upstream: Option<&str>, limit: usize) -> Vec<String> {
    let mut args: Vec<String> = ["log", "--topo-order", "-z", "--decorate=full", FORMAT]
        .into_iter()
        .map(str::to_owned)
        .collect();
    args.push(format!("--max-count={limit}"));
    match scope {
        LogScope::All => args.push("--all".into()),
        LogScope::Auto => {
            args.push("HEAD".into());
            if let Some(upstream) = upstream.filter(|name| !name.trim().is_empty()) {
                args.push(upstream.to_owned());
            }
        }
    }
    args.push("--".into());
    args
}

/// Interpreta la salida de [`log_args`].
pub fn parse(output: &str) -> Vec<Commit> {
    output
        .split('\0')
        .filter_map(|record| {
            let record = record.trim_start_matches('\n');
            if record.is_empty() {
                return None;
            }
            let mut fields = record.splitn(6, FIELD);
            let id = fields.next()?.trim().to_owned();
            if id.is_empty() {
                return None;
            }
            let parents = fields
                .next()?
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            let author = fields.next()?.to_owned();
            let time = fields.next()?.trim().parse().unwrap_or(0);
            let refs = parse_refs(fields.next()?);
            let subject = fields.next().unwrap_or_default().trim_end().to_owned();
            Some(Commit {
                id,
                parents,
                author,
                time,
                refs,
                subject,
            })
        })
        .collect()
}

/// Refs de `%D` (con `--decorate=full`, aunque también entiende las cortas).
fn parse_refs(decoration: &str) -> Vec<RefLabel> {
    let mut refs = Vec::new();
    for item in decoration.split(", ").map(str::trim) {
        if item.is_empty() {
            continue;
        }
        if let Some(branch) = item.strip_prefix("HEAD -> ") {
            let name = branch.strip_prefix("refs/heads/").unwrap_or(branch);
            refs.push(RefLabel {
                name: name.to_owned(),
                kind: RefKind::Head,
            });
            continue;
        }
        if item == "HEAD" {
            refs.push(RefLabel {
                name: "HEAD".into(),
                kind: RefKind::Head,
            });
            continue;
        }
        // `tag: refs/tags/v1` o `tag: v1`.
        let (name, kind) = if let Some(tag) = item.strip_prefix("tag: ") {
            (tag.strip_prefix("refs/tags/").unwrap_or(tag), RefKind::Tag)
        } else if let Some(tag) = item.strip_prefix("refs/tags/") {
            (tag, RefKind::Tag)
        } else if let Some(remote) = item.strip_prefix("refs/remotes/") {
            (remote, RefKind::Remote)
        } else if let Some(branch) = item.strip_prefix("refs/heads/") {
            (branch, RefKind::Branch)
        } else {
            (item, RefKind::Branch)
        };
        // `origin/HEAD` solo repite la rama por defecto del remoto.
        if kind == RefKind::Remote && name.ends_with("/HEAD") {
            continue;
        }
        if kind == RefKind::Branch && name.starts_with("refs/") {
            // refs/stash y similares: no son ramas.
            continue;
        }
        refs.push(RefLabel {
            name: name.to_owned(),
            kind,
        });
    }
    refs
}

/// Lee como mucho `limit` commits de `scope`.
pub fn read(
    repo: &Repo,
    scope: &LogScope,
    upstream: Option<&str>,
    limit: usize,
    timeout: Duration,
) -> Result<Vec<Commit>, GitError> {
    let args = log_args(scope, upstream, limit);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let bytes = crate::cli::run(repo, &args, timeout)?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

/// Argumentos de `git diff-tree` con los archivos de `id`. Un merge se
/// compara con su primer padre; el commit raíz, con el árbol vacío.
pub fn commit_files_args(id: &str, first_parent: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = ["diff-tree", "-r", "-M", "--name-status", "-z"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    match first_parent {
        Some(parent) => args.extend([parent.to_owned(), id.to_owned()]),
        None => args.extend(["--root".into(), "--no-commit-id".into(), id.to_owned()]),
    }
    args
}

/// Interpreta `--name-status -z`: `M\0ruta\0`, `R100\0vieja\0nueva\0`.
pub fn parse_name_status(output: &str) -> Vec<CommitFile> {
    let mut files = Vec::new();
    let mut fields = output.split('\0').filter(|field| !field.is_empty());
    while let Some(code) = fields.next() {
        let Some(letter) = code.trim().chars().next() else {
            continue;
        };
        let change = Change::from_char(letter);
        let renamed = matches!(change, Change::Renamed | Change::Copied);
        let Some(first) = fields.next() else {
            break;
        };
        let (path, orig_path) = if renamed {
            match fields.next() {
                Some(new) => (new.to_owned(), Some(first.to_owned())),
                None => (first.to_owned(), None),
            }
        } else {
            (first.to_owned(), None)
        };
        files.push(CommitFile {
            path,
            orig_path,
            change,
        });
    }
    files
}

/// Lee los archivos cambiados en `commit`.
pub fn read_commit_files(
    repo: &Repo,
    commit: &Commit,
    timeout: Duration,
) -> Result<Vec<CommitFile>, GitError> {
    let args = commit_files_args(&commit.id, commit.parents.first().map(String::as_str));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let bytes = crate::cli::run(repo, &args, timeout)?;
    Ok(parse_name_status(&String::from_utf8_lossy(&bytes)))
}

/// Líneas y archivos cambiados de un commit (`--shortstat`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShortStat {
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

/// Detalles de un commit para la tarjeta del grafo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitDetails {
    /// Fecha de autor en hora local (`dd/mm/aaaa hh:mm`).
    pub date: String,
    /// Mensaje completo (asunto y cuerpo).
    pub message: String,
    /// `None` si el commit no cambia archivos (o es un merge vacío).
    pub stat: Option<ShortStat>,
}

/// Argumentos de `git show` con fecha local, mensaje y `--shortstat` de
/// `id` (un merge, contra su primer padre).
pub fn details_args(id: &str) -> Vec<String> {
    [
        "show",
        "--first-parent",
        "--shortstat",
        "--date=format-local:%d/%m/%Y %H:%M",
        "--format=%ad%x1f%B%x00",
        id,
        "--",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Interpreta la salida de [`details_args`].
pub fn parse_details(output: &str) -> CommitDetails {
    let (head, tail) = output.split_once('\0').unwrap_or((output, ""));
    let (date, message) = head.split_once(FIELD).unwrap_or(("", head));
    CommitDetails {
        date: date.trim().to_owned(),
        message: message.trim_end().to_owned(),
        stat: tail
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .and_then(parse_shortstat),
    }
}

/// `4 files changed, 17 insertions(+), 13 deletions(-)` (cada parte puede
/// faltar).
fn parse_shortstat(line: &str) -> Option<ShortStat> {
    let mut stat = ShortStat::default();
    let mut found = false;
    for part in line.split(',') {
        let mut words = part.split_whitespace();
        let (Some(number), Some(word)) = (words.next(), words.next()) else {
            continue;
        };
        let Ok(number) = number.parse::<u32>() else {
            continue;
        };
        if word.starts_with("file") {
            stat.files = number;
        } else if word.starts_with("insertion") {
            stat.insertions = number;
        } else if word.starts_with("deletion") {
            stat.deletions = number;
        } else {
            continue;
        }
        found = true;
    }
    found.then_some(stat)
}

/// Lee fecha, mensaje y estadística de `id`.
pub fn read_details(repo: &Repo, id: &str, timeout: Duration) -> Result<CommitDetails, GitError> {
    let args = details_args(id);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let bytes = crate::cli::run(repo, &args, timeout)?;
    Ok(parse_details(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, parents: &str, refs: &str, subject: &str) -> String {
        format!("{id}\u{1f}{parents}\u{1f}Ana\u{1f}1700000000\u{1f}{refs}\u{1f}{subject}\0")
    }

    #[test]
    fn parses_commits_with_parents_and_refs() {
        let output = [
            record(
                "aaaaaaaaaa",
                "bbbbbbbbbb cccccccccc",
                "HEAD -> refs/heads/main, refs/remotes/origin/main, refs/remotes/origin/HEAD, tag: refs/tags/v1.0",
                "Merge branch 'dev'",
            ),
            format!("\n{}", record("bbbbbbbbbb", "", "", "feat: ✨ inicio")),
        ]
        .concat();
        let commits = parse(&output);
        assert_eq!(commits.len(), 2);
        let merge = &commits[0];
        assert_eq!(merge.short(), "aaaaaaa");
        assert_eq!(merge.parents, ["bbbbbbbbbb", "cccccccccc"]);
        assert_eq!(merge.time, 1_700_000_000);
        assert!(merge.is_head());
        assert_eq!(
            merge.refs,
            [
                RefLabel {
                    name: "main".into(),
                    kind: RefKind::Head
                },
                RefLabel {
                    name: "origin/main".into(),
                    kind: RefKind::Remote
                },
                RefLabel {
                    name: "v1.0".into(),
                    kind: RefKind::Tag
                },
            ]
        );
        assert!(commits[1].parents.is_empty());
        assert_eq!(commits[1].subject, "feat: ✨ inicio");
    }

    #[test]
    fn detached_head_and_short_refs() {
        let refs = parse_refs("HEAD, tag: v2, dev");
        assert_eq!(refs[0].kind, RefKind::Head);
        assert_eq!(refs[1].kind, RefKind::Tag);
        assert_eq!(refs[1].name, "v2");
        assert_eq!(refs[2].kind, RefKind::Branch);
    }

    #[test]
    fn subject_may_contain_separators() {
        let commits = parse(&record("a1", "", "", "fix: a\u{1f}b"));
        assert_eq!(commits[0].subject, "fix: a\u{1f}b");
    }

    #[test]
    fn log_args_by_scope() {
        let auto = log_args(&LogScope::Auto, Some("origin/main"), 50);
        assert!(auto.contains(&"--max-count=50".to_owned()));
        assert!(auto.ends_with(&["HEAD".into(), "origin/main".into(), "--".into()]));
        let all = log_args(&LogScope::All, Some("origin/main"), 10);
        assert!(all.contains(&"--all".to_owned()));
        assert!(!all.contains(&"HEAD".to_owned()));
    }

    #[test]
    fn name_status_with_renames() {
        let files = parse_name_status("M\0src/a.rs\0R087\0old.rs\0src/new.rs\0A\0b.txt\0");
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].change, Change::Modified);
        assert_eq!(files[0].name(), "a.rs");
        assert_eq!(files[0].dir(), "src");
        assert_eq!(files[1].change, Change::Renamed);
        assert_eq!(files[1].path, "src/new.rs");
        assert_eq!(files[1].orig_path.as_deref(), Some("old.rs"));
        assert_eq!(files[2].change, Change::Added);
        assert_eq!(files[2].dir(), "");
    }

    #[test]
    fn commit_files_args_for_merge_and_root() {
        assert_eq!(
            commit_files_args("c", Some("p")).last().map(String::as_str),
            Some("c")
        );
        assert!(commit_files_args("c", None).contains(&"--root".to_owned()));
    }

    #[test]
    fn details_with_and_without_stat() {
        let details = parse_details(
            "14/12/2026 08:27\u{1f}release: 0.9.0\n\nCuerpo\nlargo\n\0\n\n 4 files changed, 17 insertions(+), 13 deletions(-)\n",
        );
        assert_eq!(details.date, "14/12/2026 08:27");
        assert_eq!(details.message, "release: 0.9.0\n\nCuerpo\nlargo");
        assert_eq!(
            details.stat,
            Some(ShortStat {
                files: 4,
                insertions: 17,
                deletions: 13
            })
        );
        let only = parse_details("01/01/2026 10:00\u{1f}x\0\n 1 file changed, 2 insertions(+)\n");
        assert_eq!(
            only.stat,
            Some(ShortStat {
                files: 1,
                insertions: 2,
                deletions: 0
            })
        );
        assert_eq!(parse_details("01/01/2026 10:00\u{1f}merge\0").stat, None);
        assert!(details_args("abc").contains(&"abc".to_owned()));
    }
}
