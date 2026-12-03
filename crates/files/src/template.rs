//! Expansión de marcadores en el comando de una acción.
//!
//! | marcador | valor (citado para la shell) |
//! |---|---|
//! | `{path}` | ruta absoluta del archivo |
//! | `{rel}` | ruta relativa al proyecto |
//! | `{dir}` | carpeta del archivo |
//! | `{name}` | nombre con extensión |
//! | `{stem}` | nombre sin extensión |
//! | `{root}` | raíz del proyecto |
//! | `{tag}` | slug de la carpeta raíz (para `docker build -t`), sin citar |
//!
//! `{{` y `}}` producen llaves literales; un marcador desconocido se deja tal
//! cual para que el usuario vea el error en la terminal.

use crate::entry::{name_of, parent_rel};
use crate::location::ProjectLocation;
use axf_core::{DropPathStyle, quote_path};
use std::path::Path;

/// Expande `command` para el archivo `rel` del proyecto. `None` si algún
/// valor no se puede citar (nombre con caracteres de control).
pub fn expand(
    command: &str,
    location: &ProjectLocation,
    rel: &str,
    style: DropPathStyle,
) -> Option<String> {
    let mut output = String::with_capacity(command.len() + 64);
    let mut rest = command;
    while let Some(index) = rest.find(['{', '}']) {
        output.push_str(&rest[..index]);
        let tail = &rest[index..];
        if let Some(after) = tail.strip_prefix("{{") {
            output.push('{');
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix("}}") {
            output.push('}');
            rest = after;
            continue;
        }
        if tail.starts_with('{')
            && let Some(end) = tail.find('}')
            && let Some(value) = placeholder(&tail[1..end], location, rel, style)
        {
            output.push_str(&value?);
            rest = &tail[end + 1..];
            continue;
        }
        output.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    output.push_str(rest);
    Some(output)
}

/// Valor de un marcador conocido (`Some(None)` si no se puede citar), o
/// `None` si el marcador no existe.
fn placeholder(
    key: &str,
    location: &ProjectLocation,
    rel: &str,
    style: DropPathStyle,
) -> Option<Option<String>> {
    let name = name_of(rel);
    let quoted = |path: &Path| quote_path(path, style);
    Some(match key {
        "path" => quoted(&location.native_path(rel)),
        "dir" => quoted(&location.native_path(parent_rel(rel))),
        "root" => quoted(&location.native_path("")),
        "rel" => quoted(Path::new(&native_rel(rel, style))),
        "name" => quoted(Path::new(name)),
        "stem" => {
            let stem = name
                .rsplit_once('.')
                .filter(|(stem, _)| !stem.is_empty())
                .map_or(name, |(stem, _)| stem);
            quoted(Path::new(stem))
        }
        "tag" => Some(tag(&location.root_name())),
        _ => return None,
    })
}

/// La ruta relativa con el separador de la shell.
fn native_rel(rel: &str, style: DropPathStyle) -> String {
    match style {
        DropPathStyle::Windows => rel.replace('/', "\\"),
        DropPathStyle::Posix | DropPathStyle::Wsl => rel.to_owned(),
    }
}

/// Nombre de imagen Docker válido: minúsculas, dígitos, `-`, `_` y `.`.
fn tag(name: &str) -> String {
    let mut tag: String = name
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '-'
            }
        })
        .collect();
    tag = tag
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_owned();
    if tag.is_empty() {
        "axfterm-image".to_owned()
    } else {
        tag
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn local() -> ProjectLocation {
        ProjectLocation::Local(PathBuf::from(r"C:\Proyectos\Mi App"))
    }

    fn wsl() -> ProjectLocation {
        ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/juan/app".into(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_shell_gets_double_quoted_paths() {
        let line = expand(
            "docker compose -f {path} up -d",
            &local(),
            "deploy/docker-compose.yml",
            DropPathStyle::Windows,
        );
        assert_eq!(
            line.as_deref(),
            Some(r#"docker compose -f "C:\Proyectos\Mi App\deploy\docker-compose.yml" up -d"#)
        );
        assert_eq!(
            expand(
                "{rel} {dir}",
                &local(),
                "deploy/a.yml",
                DropPathStyle::Windows
            )
            .as_deref(),
            Some(r#""deploy\a.yml" "C:\Proyectos\Mi App\deploy""#)
        );
    }

    #[test]
    fn wsl_shell_gets_posix_paths() {
        let line = expand(
            "docker build -f {path} -t {tag} {dir}",
            &wsl(),
            "api/Dockerfile",
            DropPathStyle::Wsl,
        );
        assert_eq!(
            line.as_deref(),
            Some("docker build -f '/home/juan/app/api/Dockerfile' -t app '/home/juan/app/api'")
        );
    }

    #[test]
    fn names_stems_braces_and_unknown_markers() {
        assert_eq!(
            expand(
                "echo {name} {stem} {{x}} {nope}",
                &wsl(),
                "src/main.rs",
                DropPathStyle::Posix
            )
            .as_deref(),
            Some("echo 'main.rs' 'main' {x} {nope}")
        );
        assert_eq!(
            expand("{stem}", &wsl(), ".env", DropPathStyle::Posix).as_deref(),
            Some("'.env'")
        );
        assert_eq!(
            expand("sin marcadores {", &wsl(), "a", DropPathStyle::Posix).as_deref(),
            Some("sin marcadores {")
        );
    }

    #[test]
    fn tags_are_docker_safe() {
        assert_eq!(tag("Mi App"), "mi-app");
        assert_eq!(tag("__"), "axfterm-image");
        assert_eq!(tag("api.v2"), "api.v2");
    }
}
