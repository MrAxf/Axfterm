//! Rutas POSIX del explorador de carpetas (WSL y SSH): interpretar lo
//! escrito, unir, subir de nivel y filtrar subcarpetas. Lógica pura, sin
//! procesos ni GPUI.
//!
//! El campo del diálogo contiene siempre una ruta: la parte hasta la última
//! `/` es la carpeta que se lista y lo que sigue filtra sus subcarpetas, como
//! el autocompletado de una shell.

/// Lo escrito en el campo, ya interpretado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    /// Carpeta absoluta y normalizada cuyas subcarpetas se listan.
    pub(crate) dir: String,
    /// Texto tras la última `/`: filtra las subcarpetas de `dir`.
    pub(crate) filter: String,
}

impl Query {
    /// Ruta que se añadiría como proyecto: `dir`, o `dir/filter` si hay filtro.
    pub(crate) fn target(&self) -> String {
        if self.filter.is_empty() {
            self.dir.clone()
        } else {
            join(&self.dir, &self.filter)
        }
    }
}

/// Interpreta el campo. `~` es el home de la máquina y una ruta relativa
/// también parte del home (o de `/` si aún no se conoce).
pub(crate) fn parse(input: &str, home: Option<&str>) -> Query {
    let base = home.unwrap_or("/");
    let input = input.trim_start();
    let absolute = if input.is_empty() || input == "~" {
        format!("{}/", base.trim_end_matches('/'))
    } else if let Some(rest) = input.strip_prefix("~/") {
        join(base, rest)
    } else if input.starts_with('/') {
        input.to_owned()
    } else {
        join(base, input)
    };
    let (dir, filter) = match absolute.rfind('/') {
        Some(index) => (&absolute[..index], &absolute[index + 1..]),
        None => ("/", absolute.as_str()),
    };
    // `.` y `..` al final no son un filtro, sino navegación.
    let (dir, filter) = if filter == "." || filter == ".." {
        (absolute.as_str(), "")
    } else {
        (dir, filter)
    };
    Query {
        dir: normalize(dir),
        filter: filter.to_owned(),
    }
}

/// Normaliza una ruta absoluta: sin `//`, `.` ni `..`. La raíz es `/`.
pub(crate) fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Une una carpeta con un nombre de subcarpeta.
pub(crate) fn join(parent: &str, child: &str) -> String {
    format!("{}/{child}", parent.trim_end_matches('/'))
}

/// Carpeta padre; la raíz se queda en `/`.
pub(crate) fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(index) => trimmed[..index].to_owned(),
    }
}

/// Texto del campo para mostrar el contenido de `dir`: siempre acaba en `/`.
pub(crate) fn field_value(dir: &str) -> String {
    if dir == "/" {
        "/".to_owned()
    } else {
        format!("{}/", dir.trim_end_matches('/'))
    }
}

/// Muestra `dir` con `~` en lugar del home.
pub(crate) fn display(dir: &str, home: Option<&str>) -> String {
    match home {
        Some(home) if home != "/" && dir == home => "~".to_owned(),
        Some(home) if home != "/" => match dir.strip_prefix(home) {
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => dir.to_owned(),
        },
        _ => dir.to_owned(),
    }
}

/// Segmentos clicables de `dir`: `(etiqueta, ruta)` desde la raíz. Dentro
/// del home, sus segmentos se resumen en un único `~`.
pub(crate) fn breadcrumbs(dir: &str, home: Option<&str>) -> Vec<(String, String)> {
    let mut crumbs = vec![("/".to_owned(), "/".to_owned())];
    let mut current = String::new();
    let mut rest = dir;
    if let Some(home) = home.filter(|home| *home != "/") {
        let inside = dir == home
            || dir
                .strip_prefix(home)
                .is_some_and(|tail| tail.starts_with('/'));
        if inside {
            crumbs.push(("~".to_owned(), home.to_owned()));
            current = home.trim_end_matches('/').to_owned();
            rest = &dir[home.len()..];
        }
    }
    for part in rest.split('/').filter(|part| !part.is_empty()) {
        current.push('/');
        current.push_str(part);
        crumbs.push((part.to_owned(), current.clone()));
    }
    crumbs
}

/// Nombre con el que se propondría el proyecto: el último segmento de la
/// ruta (`None` en la raíz).
pub(crate) fn last_segment(dir: &str) -> Option<String> {
    dir.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(display_name)
}

/// Una subcarpeta que pasa el filtro y el tramo del nombre que coincide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    /// Índice en la lista de entradas.
    pub(crate) index: usize,
    /// Rango en bytes del nombre que coincide con el filtro.
    pub(crate) range: std::ops::Range<usize>,
}

/// Filtra `entries` sin distinguir mayúsculas: primero las que empiezan por
/// el filtro, después las que lo contienen. Las ocultas (`.algo`) solo
/// aparecen si el filtro empieza por `.`.
pub(crate) fn filter(entries: &[String], filter: &str) -> Vec<Match> {
    let show_hidden = filter.starts_with('.');
    let needle = filter.to_lowercase();
    let mut prefixed = Vec::new();
    let mut contained = Vec::new();
    for (index, name) in entries.iter().enumerate() {
        if name.starts_with('.') && !show_hidden {
            continue;
        }
        if needle.is_empty() {
            prefixed.push(Match { index, range: 0..0 });
            continue;
        }
        let Some(range) = find_ignore_case(name, &needle) else {
            continue;
        };
        let bucket = if range.start == 0 {
            &mut prefixed
        } else {
            &mut contained
        };
        bucket.push(Match { index, range });
    }
    prefixed.extend(contained);
    prefixed
}

/// Busca `needle` (ya en minúsculas) en `name` y devuelve su rango en bytes
/// de `name`, aunque el paso a minúsculas cambie la longitud de algún carácter.
fn find_ignore_case(name: &str, needle: &str) -> Option<std::ops::Range<usize>> {
    let starts: Vec<usize> = name.char_indices().map(|(byte, _)| byte).collect();
    for &start in &starts {
        let mut lowered = String::new();
        for (offset, ch) in name[start..].char_indices() {
            lowered.extend(ch.to_lowercase());
            if lowered.len() >= needle.len() {
                if lowered == needle {
                    return Some(start..start + offset + ch.len_utf8());
                }
                break;
            }
            if !needle.starts_with(lowered.as_str()) {
                break;
            }
        }
    }
    None
}

/// Texto seguro para una fila: los caracteres de control se muestran como `?`.
pub(crate) fn display_name(name: &str) -> String {
    name.chars()
        .map(|ch| if ch.is_control() { '?' } else { ch })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Option<&str> = Some("/home/ana");

    fn query(dir: &str, filter: &str) -> Query {
        Query {
            dir: dir.to_owned(),
            filter: filter.to_owned(),
        }
    }

    #[test]
    fn parse_splits_directory_and_filter() {
        assert_eq!(parse("/home/ana/pro", HOME), query("/home/ana", "pro"));
        assert_eq!(parse("/home/ana/", HOME), query("/home/ana", ""));
        assert_eq!(parse("/", HOME), query("/", ""));
        assert_eq!(parse("/us", HOME), query("/", "us"));
    }

    #[test]
    fn parse_expands_home_and_relative_paths() {
        assert_eq!(parse("", HOME), query("/home/ana", ""));
        assert_eq!(parse("~", HOME), query("/home/ana", ""));
        assert_eq!(parse("~/co", HOME), query("/home/ana", "co"));
        assert_eq!(parse("src/a", HOME), query("/home/ana/src", "a"));
        assert_eq!(parse("~", None), query("/", ""));
    }

    #[test]
    fn parse_normalizes_dots_and_double_slashes() {
        assert_eq!(parse("/home//ana/./x/../", HOME), query("/home/ana", ""));
        assert_eq!(parse("/home/ana/..", HOME), query("/home", ""));
        assert_eq!(parse("/..", HOME), query("/", ""));
    }

    #[test]
    fn target_joins_the_filter() {
        assert_eq!(parse("/home/ana/app", HOME).target(), "/home/ana/app");
        assert_eq!(parse("/home/ana/", HOME).target(), "/home/ana");
        assert_eq!(parse("/", HOME).target(), "/");
    }

    #[test]
    fn paths_join_and_ascend() {
        assert_eq!(join("/", "home"), "/home");
        assert_eq!(join("/home/ana", "app"), "/home/ana/app");
        assert_eq!(parent("/home/ana/app"), "/home/ana");
        assert_eq!(parent("/home"), "/");
        assert_eq!(parent("/"), "/");
        assert_eq!(field_value("/"), "/");
        assert_eq!(field_value("/home"), "/home/");
    }

    #[test]
    fn display_uses_tilde_for_home() {
        assert_eq!(display("/home/ana", HOME), "~");
        assert_eq!(display("/home/ana/src", HOME), "~/src");
        assert_eq!(display("/home/anabel", HOME), "/home/anabel");
        assert_eq!(display("/mnt/c", HOME), "/mnt/c");
    }

    #[test]
    fn breadcrumbs_start_at_root() {
        assert_eq!(
            breadcrumbs("/home/ana", None),
            vec![
                ("/".to_owned(), "/".to_owned()),
                ("home".to_owned(), "/home".to_owned()),
                ("ana".to_owned(), "/home/ana".to_owned()),
            ]
        );
        assert_eq!(breadcrumbs("/", HOME).len(), 1);
    }

    #[test]
    fn breadcrumbs_fold_the_home_into_a_tilde() {
        assert_eq!(
            breadcrumbs("/home/ana/web", HOME),
            vec![
                ("/".to_owned(), "/".to_owned()),
                ("~".to_owned(), "/home/ana".to_owned()),
                ("web".to_owned(), "/home/ana/web".to_owned()),
            ]
        );
        assert_eq!(breadcrumbs("/home/ana", HOME).len(), 2);
        // Un prefijo que no es carpeta no cuenta como home.
        assert_eq!(breadcrumbs("/home/anabel", HOME).len(), 3);
    }

    #[test]
    fn last_segment_names_the_project() {
        assert_eq!(last_segment("/home/ana/web").as_deref(), Some("web"));
        assert_eq!(last_segment("/srv/"), Some("srv".to_owned()));
        assert_eq!(last_segment("/"), None);
    }

    #[test]
    fn filter_ranks_prefix_before_substring_and_hides_dotfiles() {
        let entries: Vec<String> = [".config", "app", "MyApp", "docs", "apple"]
            .map(str::to_owned)
            .to_vec();
        let names = |matches: Vec<Match>| -> Vec<&str> {
            matches
                .iter()
                .map(|found| entries[found.index].as_str())
                .collect()
        };
        assert_eq!(
            names(filter(&entries, "")),
            ["app", "MyApp", "docs", "apple"]
        );
        assert_eq!(names(filter(&entries, "APP")), ["app", "apple", "MyApp"]);
        assert_eq!(names(filter(&entries, ".c")), [".config"]);
        assert_eq!(filter(&entries, "app")[2].range, 2..5);
    }

    #[test]
    fn filter_ranges_are_byte_ranges_of_the_original_name() {
        let entries = vec!["Año Ñandú".to_owned()];
        let found = filter(&entries, "ñand");
        assert_eq!(found.len(), 1);
        assert_eq!(&entries[0][found[0].range.clone()], "Ñand");
    }

    #[test]
    fn control_characters_are_hidden_in_rows() {
        assert_eq!(display_name("a\nb"), "a?b");
    }
}
