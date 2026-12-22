//! Listado de una carpeta del proyecto, local o dentro de una distro WSL.
//!
//! Las funciones bloquean (disco o `wsl.exe`): el llamador las ejecuta en el
//! executor de fondo.

use crate::entry::{Entry, EntryKind, join_rel, sort_entries};
use crate::pattern::PatternSet;
use crate::wsl::{self, COLD_TIMEOUT, TIMEOUT, WslError};
use std::path::Path;

/// Nombres que nunca se muestran.
const ALWAYS_HIDDEN: &[&str] = &[".git"];
/// Carpetas pesadas que se ocultan en WSL cuando se respeta `.gitignore`,
/// porque allí no se lee `.gitignore` (costaría otra llamada a `wsl.exe`).
pub(crate) const WSL_IGNORED: &[&str] = &["node_modules", "target", "__pycache__", ".venv"];

/// Qué se muestra al listar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListOptions {
    /// Mostrar ocultos (nombres con `.` y, en Windows, el atributo oculto).
    pub show_hidden: bool,
    /// Respetar `.gitignore` (local) o la lista de carpetas pesadas (WSL).
    pub respect_gitignore: bool,
    /// Patrones de `[files] exclude`.
    pub exclude: PatternSet,
}

impl ListOptions {
    /// Opciones desde `[files]`.
    pub fn from_config(files: &axf_config::FilesConfig) -> Self {
        Self {
            show_hidden: files.show_hidden,
            respect_gitignore: files.respect_gitignore,
            exclude: PatternSet::new(&files.exclude),
        }
    }

    /// ¿Se oculta la entrada `name` de la carpeta relativa `parent`?
    pub(crate) fn hides(&self, parent: &str, name: &str) -> bool {
        ALWAYS_HIDDEN.contains(&name)
            || (!self.show_hidden && name.starts_with('.'))
            || self.exclude.matches(name, &join_rel(parent, name))
    }
}

/// Fallo al listar una carpeta.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    /// Error de disco local.
    #[error("no se pudo leer «{path}»: {message}")]
    Io {
        /// Ruta afectada.
        path: String,
        /// Detalle.
        message: String,
    },
    /// Error de WSL.
    #[error(transparent)]
    Wsl(#[from] WslError),
}

/// Lista `dir` (absoluta) de un proyecto local. `rel` es su ruta relativa,
/// para los patrones con `/`.
pub fn list_local(dir: &Path, rel: &str, options: &ListOptions) -> Result<Vec<Entry>, ListError> {
    let io_error = |error: &dyn std::fmt::Display| ListError::Io {
        path: dir.display().to_string(),
        message: error.to_string(),
    };
    let metadata = std::fs::metadata(dir).map_err(|error| io_error(&error))?;
    if !metadata.is_dir() {
        return Err(io_error(&"no es una carpeta"));
    }
    let respect = options.respect_gitignore;
    let walker = ignore::WalkBuilder::new(dir)
        .max_depth(Some(1))
        .hidden(!options.show_hidden)
        .git_ignore(respect)
        .git_global(respect)
        .git_exclude(respect)
        .ignore(respect)
        .parents(respect)
        .follow_links(false)
        .build();
    let mut entries = Vec::new();
    for item in walker {
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                tracing::debug!("entrada ilegible en {}: {error}", dir.display());
                continue;
            }
        };
        if item.depth() == 0 {
            continue;
        }
        let Some(name) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if options.hides(rel, &name) {
            continue;
        }
        let symlink = item.path_is_symlink();
        let is_dir = if symlink {
            std::fs::metadata(item.path()).is_ok_and(|meta| meta.is_dir())
        } else {
            item.file_type().is_some_and(|kind| kind.is_dir())
        };
        let kind = if is_dir {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        entries.push(Entry {
            name,
            kind,
            symlink,
        });
        if entries.len() > crate::entry::MAX_ENTRIES {
            break;
        }
    }
    sort_entries(&mut entries);
    Ok(entries)
}

/// Lista `dir` (ruta POSIX absoluta) dentro de la distro.
///
/// `find -L -printf "%y %f\0"` da tipo y nombre separados por NUL; si la
/// distro no trae GNU find se recurre a `ls -1pA`.
pub fn list_wsl(
    distro: &str,
    dir: &str,
    rel: &str,
    options: &ListOptions,
) -> Result<Vec<Entry>, ListError> {
    let output = wsl::run(
        wsl::command(
            distro,
            &[
                "--",
                "/usr/bin/find",
                "-L",
                dir,
                "-mindepth",
                "1",
                "-maxdepth",
                "1",
                "-printf",
                // `wsl.exe` consume una barra invertida al reenviar argv.
                "%y %f\\\\0",
            ],
        ),
        COLD_TIMEOUT,
    )?;
    let stderr = wsl::decode(&output.stderr);
    let mut entries = if output.status.success() {
        parse_find(&output.stdout)
    } else if output.status.code() == Some(127)
        || stderr.contains("unknown predicate")
        || stderr.contains("not found")
    {
        list_wsl_with_ls(distro, dir)?
    } else {
        // `find` sale con error si una subcarpeta no se puede leer, pero lista
        // las demás.
        let entries = parse_find(&output.stdout);
        if entries.is_empty() {
            return Err(wsl::classify(&stderr, distro, dir).into());
        }
        entries
    };
    entries.retain(|entry| {
        !options.hides(rel, &entry.name)
            && !(options.respect_gitignore
                && entry.is_dir()
                && WSL_IGNORED.contains(&entry.name.as_str()))
    });
    sort_entries(&mut entries);
    Ok(entries)
}

fn list_wsl_with_ls(distro: &str, dir: &str) -> Result<Vec<Entry>, ListError> {
    let output = wsl::run(
        wsl::command(distro, &["--", "/bin/ls", "-1pA", "--", dir]),
        TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(wsl::classify(&wsl::decode(&output.stderr), distro, dir).into());
    }
    Ok(parse_ls(&wsl::decode(&output.stdout)))
}

/// `"<tipo> <nombre>\0"…` → entradas. `l` (enlace roto) cuenta como archivo.
fn parse_find(bytes: &[u8]) -> Vec<Entry> {
    wsl::parse_nul_names(bytes)
        .into_iter()
        .filter_map(|line| {
            let (kind, name) = line.split_once(' ')?;
            let kind = if kind == "d" {
                EntryKind::Dir
            } else {
                EntryKind::File
            };
            Some(Entry {
                name: name.to_owned(),
                kind,
                symlink: false,
            })
        })
        .collect()
}

/// Salida de `ls -1pA`: las carpetas terminan en `/`.
fn parse_ls(text: &str) -> Vec<Entry> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| match line.strip_suffix('/') {
            Some(dir) => Entry::new(dir, EntryKind::Dir),
            None => Entry::new(line, EntryKind::File),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("axf_files_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crea temporal");
        dir
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn find_output_is_parsed_with_types() {
        let entries = parse_find(b"d src\0f Cargo.toml\0l roto\0f con espacio.txt\0");
        assert_eq!(entries[0], Entry::new("src", EntryKind::Dir));
        assert_eq!(entries[1], Entry::new("Cargo.toml", EntryKind::File));
        assert_eq!(entries[2].kind, EntryKind::File);
        assert_eq!(entries[3].name, "con espacio.txt");
    }

    #[test]
    fn ls_output_marks_directories() {
        let entries = parse_ls("src/\nREADME.md\n");
        assert_eq!(
            entries,
            vec![
                Entry::new("src", EntryKind::Dir),
                Entry::new("README.md", EntryKind::File)
            ]
        );
    }

    #[test]
    fn options_hide_git_dotfiles_and_excluded() {
        let options = ListOptions {
            show_hidden: false,
            respect_gitignore: true,
            exclude: PatternSet::new(&["*.log", "web/dist"]),
        };
        assert!(options.hides("", ".git"));
        assert!(options.hides("", ".env"));
        assert!(options.hides("", "debug.log"));
        assert!(options.hides("web", "dist"));
        assert!(!options.hides("", "dist"));
        assert!(!options.hides("", "src"));
        let visible = ListOptions {
            show_hidden: true,
            ..options
        };
        assert!(visible.hides("", ".git"));
        assert!(!visible.hides("", ".env"));
    }

    #[test]
    fn local_listing_respects_gitignore_and_sorts() {
        let dir = temp_dir("local");
        std::fs::create_dir_all(dir.join(".git")).expect("git");
        std::fs::create_dir_all(dir.join("src")).expect("src");
        std::fs::create_dir_all(dir.join("target")).expect("target");
        std::fs::write(dir.join(".gitignore"), "target/\n*.tmp\n").expect("gitignore");
        std::fs::write(dir.join("README.md"), "").expect("readme");
        std::fs::write(dir.join("borrar.tmp"), "").expect("tmp");

        let options = ListOptions {
            show_hidden: false,
            respect_gitignore: true,
            exclude: PatternSet::default(),
        };
        let entries = list_local(&dir, "", &options).expect("lista");
        assert_eq!(names(&entries), ["src", "README.md"]);

        let everything = ListOptions {
            show_hidden: true,
            respect_gitignore: false,
            exclude: PatternSet::default(),
        };
        let entries = list_local(&dir, "", &everything).expect("lista");
        assert_eq!(
            names(&entries),
            ["src", "target", ".gitignore", "borrar.tmp", "README.md"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_local_directory_is_an_error() {
        let error = list_local(
            Path::new("Z:/axfterm/no-existe"),
            "",
            &ListOptions::default(),
        );
        assert!(matches!(error, Err(ListError::Io { .. })));
    }
}
