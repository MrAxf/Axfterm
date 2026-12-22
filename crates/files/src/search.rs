//! Búsqueda por nombre en todo el proyecto (filtro del explorador).
//!
//! Recorre el árbol con las mismas reglas que el listado (ocultos,
//! `.gitignore`, `[files] exclude`) y devuelve las rutas cuyo nombre contiene
//! la consulta, sin distinguir mayúsculas. Bloquea: el llamador la ejecuta en
//! el executor de fondo.

use std::path::Path;

use crate::entry::{EntryKind, join_rel, name_of, parent_rel};
use crate::listing::{ListError, ListOptions, WSL_IGNORED};
use crate::wsl::{self, COLD_TIMEOUT};

/// Máximo de coincidencias que se devuelven.
pub const MAX_HITS: usize = 400;
/// Máximo de entradas que se recorren antes de rendirse.
const MAX_VISITED: usize = 200_000;

/// Una coincidencia.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// Ruta relativa con `/`.
    pub rel: String,
    /// Tipo.
    pub kind: EntryKind,
}

/// Resultado de una búsqueda.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    /// Coincidencias, en el orden del recorrido.
    pub hits: Vec<SearchHit>,
    /// Se cortó al llegar a [`MAX_HITS`] o al tope de entradas recorridas.
    pub truncated: bool,
}

/// Consulta normalizada: sin espacios en los extremos y en minúsculas.
/// `None` si queda vacía.
pub fn normalize_query(query: &str) -> Option<String> {
    let query = query.trim().to_lowercase();
    (!query.is_empty()).then_some(query)
}

/// ¿El nombre contiene la consulta ya normalizada?
pub fn name_matches(name: &str, query: &str) -> bool {
    name.to_lowercase().contains(query)
}

/// Acumula coincidencias hasta el tope.
struct Collector {
    query: String,
    result: SearchResult,
    visited: usize,
}

impl Collector {
    fn new(query: String) -> Self {
        Self {
            query,
            result: SearchResult::default(),
            visited: 0,
        }
    }

    /// Anota una entrada; `false` si hay que parar.
    fn push(&mut self, rel: String, kind: EntryKind) -> bool {
        self.visited += 1;
        if self.visited > MAX_VISITED {
            self.result.truncated = true;
            return false;
        }
        if name_matches(name_of(&rel), &self.query) {
            if self.result.hits.len() == MAX_HITS {
                self.result.truncated = true;
                return false;
            }
            self.result.hits.push(SearchHit { rel, kind });
        }
        true
    }
}

/// ¿Alguna carpeta de `rel` (o él mismo) está oculta por las opciones?
fn hidden(options: &ListOptions, rel: &str) -> bool {
    let mut current = rel;
    while !current.is_empty() {
        if options.hides(parent_rel(current), name_of(current)) {
            return true;
        }
        current = parent_rel(current);
    }
    false
}

/// Busca en un proyecto local con raíz `root`.
pub fn search_local(
    root: &Path,
    query: &str,
    options: &ListOptions,
) -> Result<SearchResult, ListError> {
    let Some(query) = normalize_query(query) else {
        return Ok(SearchResult::default());
    };
    if !root.is_dir() {
        return Err(ListError::Io {
            path: root.display().to_string(),
            message: "no es una carpeta".to_owned(),
        });
    }
    let respect = options.respect_gitignore;
    let prune = options.clone();
    let base = root.to_path_buf();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(!options.show_hidden)
        .git_ignore(respect)
        .git_global(respect)
        .git_exclude(respect)
        .ignore(respect)
        .parents(respect)
        .follow_links(false)
        .filter_entry(move |item| {
            let Some(rel) = relative(&base, item.path()) else {
                return true;
            };
            rel.is_empty() || !prune.hides(parent_rel(&rel), name_of(&rel))
        })
        .build();
    let mut collector = Collector::new(query);
    for item in walker {
        let Ok(item) = item else {
            continue;
        };
        if item.depth() == 0 {
            continue;
        }
        let Some(rel) = relative(root, item.path()) else {
            continue;
        };
        let kind = if item.file_type().is_some_and(|kind| kind.is_dir()) {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        if !collector.push(rel, kind) {
            break;
        }
    }
    Ok(collector.result)
}

/// Ruta relativa con `/` de `path` bajo `root`.
fn relative(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let mut rel = String::new();
    for part in rest.components() {
        rel = join_rel(&rel, part.as_os_str().to_str()?);
    }
    Some(rel)
}

/// Busca dentro de la distro con `find`, podando `.git` y, si se respeta
/// `.gitignore`, las carpetas pesadas (como el listado WSL).
pub fn search_wsl(
    distro: &str,
    root: &str,
    query: &str,
    options: &ListOptions,
) -> Result<SearchResult, ListError> {
    let Some(query) = normalize_query(query) else {
        return Ok(SearchResult::default());
    };
    // Los comodines de `-iname` y la barra invertida (que `wsl.exe` come)
    // no llegan a `find`: el filtro fino se hace aquí.
    let pattern: String = query
        .chars()
        .filter(|c| !matches!(c, '*' | '?' | '[' | ']' | '\\'))
        .collect();
    let pattern = format!("*{pattern}*");
    let mut pruned = vec![".git"];
    if options.respect_gitignore {
        pruned.extend_from_slice(WSL_IGNORED);
    }
    let mut args: Vec<&str> = vec!["--", "/usr/bin/find", root, "-mindepth", "1", "("];
    for (index, name) in pruned.iter().enumerate() {
        if index > 0 {
            args.push("-o");
        }
        args.extend_from_slice(&["-name", name]);
    }
    args.extend_from_slice(&[
        ")",
        "-prune",
        "-o",
        "-iname",
        &pattern,
        "-printf",
        // `wsl.exe` consume una barra invertida al reenviar argv.
        "%y %P\\\\0",
    ]);
    let output = wsl::run(wsl::command(distro, &args), COLD_TIMEOUT)?;
    let lines = wsl::parse_nul_names(&output.stdout);
    if !output.status.success() && lines.is_empty() {
        return Err(wsl::classify(&wsl::decode(&output.stderr), distro, root).into());
    }
    let mut collector = Collector::new(query);
    for line in lines {
        let Some((kind, rel)) = line.split_once(' ') else {
            continue;
        };
        if hidden(options, rel) {
            continue;
        }
        let kind = if kind == "d" {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        if !collector.push(rel.to_owned(), kind) {
            break;
        }
    }
    Ok(collector.result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PatternSet;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("axf_files_search_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crea temporal");
        dir
    }

    fn rels(result: &SearchResult) -> Vec<&str> {
        let mut rels: Vec<&str> = result.hits.iter().map(|hit| hit.rel.as_str()).collect();
        rels.sort_unstable();
        rels
    }

    #[test]
    fn query_is_trimmed_and_lowercased() {
        assert_eq!(normalize_query("  ReAd "), Some("read".to_owned()));
        assert_eq!(normalize_query("   "), None);
        assert!(name_matches("README.md", "read"));
        assert!(!name_matches("main.rs", "read"));
    }

    #[test]
    fn local_search_walks_subfolders_and_respects_the_rules() {
        let dir = temp_dir("local");
        std::fs::create_dir_all(dir.join(".git")).expect("git");
        std::fs::create_dir_all(dir.join("src/render")).expect("src");
        std::fs::create_dir_all(dir.join("target/render")).expect("target");
        std::fs::write(dir.join(".gitignore"), "target/\n").expect("gitignore");
        std::fs::write(dir.join("src/render/mod.rs"), "").expect("mod");
        std::fs::write(dir.join("src/Render.rs"), "").expect("render");
        std::fs::write(dir.join("src/main.rs"), "").expect("main");
        std::fs::write(dir.join("debug.log"), "").expect("log");

        let options = ListOptions {
            show_hidden: false,
            respect_gitignore: true,
            exclude: PatternSet::new(&["*.log"]),
        };
        let result = search_local(&dir, "render", &options).expect("busca");
        assert_eq!(rels(&result), ["src/Render.rs", "src/render"]);
        assert_eq!(
            result
                .hits
                .iter()
                .find(|hit| hit.rel == "src/render")
                .map(|hit| hit.kind),
            Some(EntryKind::Dir)
        );
        assert!(!result.truncated);
        assert!(
            search_local(&dir, "debug", &options)
                .expect("busca")
                .hits
                .is_empty()
        );
        assert!(
            search_local(&dir, "  ", &options)
                .expect("vacía")
                .hits
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hidden_checks_every_ancestor() {
        let options = ListOptions {
            show_hidden: false,
            respect_gitignore: false,
            exclude: PatternSet::default(),
        };
        assert!(hidden(&options, ".cache/a/b.txt"));
        assert!(hidden(&options, ".git"));
        assert!(!hidden(&options, "src/a/b.txt"));
    }
}
