//! «¿Qué ha tocado el agente?»: una foto del árbol de trabajo y lo que
//! cambió desde ella.
//!
//! La foto es una copia del índice, en un archivo aparte dentro de la
//! carpeta de git, a la que se añade todo lo que hay en el árbol: cambios
//! sin preparar y archivos sin seguimiento. Así `git diff` contra ese
//! índice enseña justo lo que cambió después, sin importar qué se preparó o
//! se confirmó entretanto, y lo que ya estaba sucio no cuenta. No toca ni el
//! índice, ni las refs, ni los archivos del repo; solo deja objetos sueltos
//! que `git gc` acaba recogiendo.
//!
//! Lo que el usuario cambie mientras el agente trabaja también cuenta: no
//! hay forma de separarlo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::Repo;
use crate::cli::{self, GitError};
use crate::discover::{self, RepoInfo};
use crate::numstat::{self, LineStat, NumStat};
use crate::ops::pathspec;

/// Prefijo de los índices de las fotos en la carpeta de git.
const PREFIX: &str = "axfterm-agent-";
/// Una foto abandonada (la app no se cerró bien) se borra pasado este rato.
const STALE: Duration = Duration::from_secs(48 * 3600);
/// Tope de archivos sin seguimiento que entran en la foto.
const MAX_UNTRACKED: usize = 2000;
/// Tope de bytes de cada uno. De los que no entran solo se recuerda el
/// nombre.
const MAX_UNTRACKED_BYTES: u64 = 4 * 1024 * 1024;

/// Foto del árbol de trabajo. Su archivo se borra al soltarla.
#[derive(Debug)]
pub struct Baseline {
    /// Ubicación del repo.
    pub info: RepoInfo,
    /// Índice de la foto, como lo ve git.
    index: String,
    /// Y como lo ve la app.
    native: PathBuf,
    /// Archivos sin seguimiento que ya existían y no caben en la foto.
    skipped: BTreeSet<String>,
}

impl Drop for Baseline {
    fn drop(&mut self) {
        // Puede no existir (foto a medias): da igual.
        let _ = std::fs::remove_file(&self.native);
    }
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

    /// Solo las rutas de `known`.
    pub fn restricted(mut self, known: &BTreeSet<String>) -> Self {
        self.files.retain(|(path, _)| known.contains(path));
        self
    }
}

/// Toma la foto. Bloquea.
pub fn capture(repo: &Repo, timeout: Duration) -> Result<Baseline, GitError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let info = discover::discover(repo, timeout)?;
    let git_dir = native_git_dir(repo, &info);
    sweep(&git_dir);
    let name = format!(
        "{PREFIX}{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut photo = Baseline {
        index: format!("{}/{name}", info.git_dir.trim_end_matches(['/', '\\'])),
        native: git_dir.join(&name),
        info,
        skipped: BTreeSet::new(),
    };
    match std::fs::copy(git_dir.join("index"), &photo.native) {
        Ok(_) => {}
        // Repo recién creado: aún no hay índice.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(GitError::Failed(error.to_string())),
    }
    // Sin rutas, `add -u` abarca el repo entero.
    cli::run_with_index(repo, &photo.index, &["add", "-u"], None, timeout)?;
    let mut specs = String::new();
    for (position, path) in untracked(repo, &photo.index, timeout)?
        .into_iter()
        .enumerate()
    {
        let fits = position < MAX_UNTRACKED
            && !path.ends_with('/')
            && std::fs::symlink_metadata(photo.info.native_path(repo, &path))
                .is_ok_and(|meta| meta.len() <= MAX_UNTRACKED_BYTES);
        if fits {
            specs.push_str(&pathspec(&path));
            specs.push('\0');
        } else {
            photo.skipped.insert(path);
        }
    }
    if !specs.is_empty() {
        let added = cli::run_with_index(
            repo,
            &photo.index,
            &[
                "add",
                "--ignore-errors",
                "--pathspec-from-file=-",
                "--pathspec-file-nul",
            ],
            Some(&specs),
            timeout,
        );
        if added.is_err() {
            // Alguno no se pudo leer: de los que falten vale el nombre.
            photo
                .skipped
                .extend(untracked(repo, &photo.index, timeout)?);
        }
    }
    Ok(photo)
}

/// Calcula lo tocado desde `baseline`. Bloquea.
pub fn touched(repo: &Repo, baseline: &Baseline, timeout: Duration) -> Result<Touched, GitError> {
    let bytes = cli::run_with_index(
        repo,
        &baseline.index,
        // Un submódulo con cambios dentro no es un archivo tocado.
        &["diff", "--numstat", "-z", "--ignore-submodules=dirty"],
        None,
        timeout,
    )?;
    let mut stats: NumStat = numstat::parse(&String::from_utf8_lossy(&bytes));
    let new = untracked(repo, &baseline.index, timeout)?;
    stats.extend(numstat::read_new(
        repo,
        &baseline.info,
        new.difference(&baseline.skipped).map(String::as_str),
    ));
    Ok(Touched {
        files: stats.into_iter().collect(),
    })
}

/// Archivos que no están en el índice `index` (ni ignorados), en todo el
/// repo aunque el proyecto sea una subcarpeta.
fn untracked(repo: &Repo, index: &str, timeout: Duration) -> Result<BTreeSet<String>, GitError> {
    let bytes = cli::run_with_index(
        repo,
        index,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
            "--",
            ":/",
        ],
        None,
        timeout,
    )?;
    Ok(axf_files::wsl::parse_nul_names(&bytes)
        .into_iter()
        .collect())
}

/// Carpeta de git como la ve la app (UNC en WSL).
fn native_git_dir(repo: &Repo, info: &RepoInfo) -> PathBuf {
    RepoInfo {
        top: info.git_dir.clone(),
        ..RepoInfo::default()
    }
    .native_path(repo, "")
}

/// Borra las fotos que dejó una sesión que no se cerró bien.
fn sweep(git_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(git_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let stale = entry.file_name().to_string_lossy().starts_with(PREFIX)
            && entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > STALE));
        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests;
