//! «¿Qué ha tocado el agente?»: una foto del repo al empezar y la diferencia
//! al terminar.
//!
//! La foto usa `git stash create`, que guarda el árbol sucio como un objeto
//! commit suelto sin tocar refs, índice ni archivos. Al terminar se compara
//! el árbol de trabajo con ese commit (o con `HEAD` si estaba limpio) y se
//! suman los archivos nuevos sin seguimiento. Lo que el usuario cambie
//! mientras tanto también cuenta: no hay forma de separarlo.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::time::Duration;

use crate::Repo;
use crate::cli::{self, GitError};
use crate::discover::{self, RepoInfo};
use crate::numstat::{self, LineStat};

/// Tope de archivos nuevos cuyas líneas se cuentan.
const MAX_NEW_FILES: usize = 200;
/// Tope de bytes leídos de cada archivo nuevo.
const MAX_NEW_FILE_BYTES: u64 = 1024 * 1024;

/// Foto del repo al empezar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline {
    /// Ubicación del repo.
    pub info: RepoInfo,
    /// Commit con el que comparar: el de `stash create` o `HEAD`; `None` en
    /// un repo sin commits.
    pub base: Option<String>,
    /// Archivos sin seguimiento que ya existían.
    pub untracked: BTreeSet<String>,
}

/// Archivos tocados desde la foto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Touched {
    /// Ruta relativa al repo y líneas (`None` si es binario o no se pudo
    /// leer).
    pub files: Vec<(String, Option<LineStat>)>,
}

impl Touched {
    /// Total de líneas.
    pub fn total(&self) -> LineStat {
        numstat::total(self.files.iter().map(|(_, stat)| stat))
    }

    /// Rutas tocadas.
    pub fn paths(&self) -> BTreeSet<String> {
        self.files.iter().map(|(path, _)| path.clone()).collect()
    }

    /// `true` si no se tocó nada.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// Toma la foto.
pub fn capture(repo: &Repo, timeout: Duration) -> Result<Baseline, GitError> {
    let info = discover::discover(repo, timeout)?;
    let stash = cli::run_text(repo, &["stash", "create"], timeout)
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|oid| !oid.is_empty());
    let base = match stash {
        Some(oid) => Some(oid),
        None => cli::run_text(repo, &["rev-parse", "--verify", "-q", "HEAD"], timeout)
            .ok()
            .map(|text| text.trim().to_owned())
            .filter(|oid| !oid.is_empty()),
    };
    let untracked = untracked(repo, timeout)?;
    Ok(Baseline {
        info,
        base,
        untracked,
    })
}

/// Calcula lo tocado desde `baseline`.
pub fn touched(repo: &Repo, baseline: &Baseline, timeout: Duration) -> Result<Touched, GitError> {
    let mut files: Vec<(String, Option<LineStat>)> = Vec::new();
    if let Some(base) = &baseline.base {
        // Sin `--`, `base` se toma como revisión: compara el árbol de
        // trabajo con ella.
        let bytes = cli::run(
            repo,
            &["diff", "--numstat", "-z", "-M", base.as_str()],
            timeout,
        )?;
        files.extend(numstat::parse(&String::from_utf8_lossy(&bytes)));
    }
    let now = untracked(repo, timeout)?;
    for (index, path) in now.difference(&baseline.untracked).enumerate() {
        let stat = (index < MAX_NEW_FILES)
            .then(|| count_lines(&baseline.info, repo, path))
            .flatten();
        files.push((path.clone(), stat));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Touched { files })
}

/// Archivos sin seguimiento (no ignorados), relativos al repo.
fn untracked(repo: &Repo, timeout: Duration) -> Result<BTreeSet<String>, GitError> {
    let bytes = cli::run(
        repo,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
        ],
        timeout,
    )?;
    Ok(axf_files::wsl::parse_nul_names(&bytes)
        .into_iter()
        .collect())
}

/// Líneas de un archivo nuevo; `None` si es binario o no se puede leer.
fn count_lines(info: &RepoInfo, repo: &Repo, path: &str) -> Option<LineStat> {
    let file = std::fs::File::open(info.native_path(repo, path)).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_NEW_FILE_BYTES).read_to_end(&mut bytes).ok()?;
    lines_in(&bytes)
}

/// Líneas de un contenido; `None` si parece binario.
fn lines_in(bytes: &[u8]) -> Option<LineStat> {
    if bytes.contains(&0) {
        return None;
    }
    let newlines = bytes.iter().filter(|byte| **byte == b'\n').count();
    let unterminated = usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
    Some(LineStat {
        added: u32::try_from(newlines + unterminated).unwrap_or(u32::MAX),
        removed: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines_of_new_files() {
        assert_eq!(lines_in(b"").map(|stat| stat.added), Some(0));
        assert_eq!(lines_in(b"a\nb\n").map(|stat| stat.added), Some(2));
        assert_eq!(lines_in(b"a\nb").map(|stat| stat.added), Some(2));
        assert_eq!(lines_in(b"\x89PNG\0\0"), None);
    }

    #[test]
    fn touched_totals_and_paths() {
        let touched = Touched {
            files: vec![
                (
                    "a.rs".into(),
                    Some(LineStat {
                        added: 3,
                        removed: 1,
                    }),
                ),
                ("b.png".into(), None),
            ],
        };
        assert_eq!(
            touched.total(),
            LineStat {
                added: 3,
                removed: 1
            }
        );
        assert_eq!(touched.paths().len(), 2);
    }
}
