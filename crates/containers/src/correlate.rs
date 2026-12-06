//! Atribución «desde dónde se ejecutó»: el escáner de procesos ve el CLI
//! (`docker run …`, `docker compose up`) colgando de la shell de una pestaña;
//! los contenedores creados mientras vivía ese proceso son de su proyecto.
//!
//! Docker no guarda la carpeta del cliente que creó un contenedor, así que
//! esta es la única pista directa fuera de Compose.

use std::time::{Duration, SystemTime};

use crate::Container;

/// Ejecutables de CLIs de contenedores.
const CLI_NAMES: &[&str] = &[
    "docker",
    "docker-compose",
    "podman",
    "podman-compose",
    "nerdctl",
];

/// Subórdenes que crean contenedores. `start` no: el contenedor ya existía.
const CREATING_SUBCOMMANDS: &[&[&str]] = &[
    &["run"],
    &["create"],
    &["container", "run"],
    &["container", "create"],
    &["compose", "up"],
    &["compose", "run"],
    &["compose", "create"],
    // `docker-compose up` / `podman-compose up`.
    &["up"],
];

/// Margen antes del arranque del proceso: el reloj del daemon (VM de Docker
/// Desktop) puede ir algo adelantado o atrasado.
const BEFORE: Duration = Duration::from_secs(2);
/// Margen tras la última vez que se vio el proceso (el escaneo es periódico).
const AFTER: Duration = Duration::from_secs(5);

/// Invocación del CLI observada en una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation<K> {
    /// Proyecto de la pestaña.
    pub owner: K,
    /// Línea de comandos.
    pub argv: Vec<String>,
    /// Arranque del proceso.
    pub started: SystemTime,
    /// Último escaneo en que seguía vivo.
    pub last_seen: SystemTime,
}

/// Nombre base en minúsculas, sin ruta ni `.exe`.
fn stem(value: &str) -> String {
    let name = value
        .trim_matches('"')
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .to_ascii_lowercase();
    name.strip_suffix(".exe").map(str::to_owned).unwrap_or(name)
}

/// `true` si el proceso es un CLI de contenedores.
pub fn is_cli(process_name: &str) -> bool {
    CLI_NAMES.contains(&stem(process_name).as_str())
}

/// Argumentos posicionales tras el ejecutable, saltando opciones globales
/// (`docker --context x run` → `["run", …]`).
fn positionals(argv: &[String]) -> Vec<&str> {
    let mut result = Vec::new();
    let mut skip_value = false;
    for argument in argv.iter().skip(1) {
        if skip_value {
            skip_value = false;
            continue;
        }
        if let Some(option) = argument.strip_prefix('-') {
            // Opciones globales con valor separado.
            skip_value = !option.contains('=')
                && matches!(
                    option,
                    "-context"
                        | "c"
                        | "H"
                        | "-host"
                        | "-config"
                        | "l"
                        | "-log-level"
                        | "f"
                        | "-file"
                        | "p"
                        | "-project-name"
                );
            continue;
        }
        result.push(argument.as_str());
        if result.len() == 2 {
            break;
        }
    }
    result
}

/// `true` si la invocación crea contenedores.
pub fn creates_containers(argv: &[String]) -> bool {
    let words = positionals(argv);
    CREATING_SUBCOMMANDS
        .iter()
        .any(|pattern| words.len() >= pattern.len() && words[..pattern.len()] == **pattern)
}

/// Valor de `--name X` / `--name=X`.
pub fn requested_name(argv: &[String]) -> Option<&str> {
    let mut iter = argv.iter();
    while let Some(argument) = iter.next() {
        if argument == "--name" {
            return iter.next().map(String::as_str);
        }
        if let Some(name) = argument.strip_prefix("--name=") {
            return Some(name);
        }
    }
    None
}

/// Asignaciones `(id del contenedor, proyecto)` para los contenedores que
/// aún no tienen dueño. Un contenedor con candidatos de proyectos distintos
/// por tiempo se deja sin asignar: mejor sin dueño que con uno equivocado.
pub fn attribute<'c, K: Copy + PartialEq>(
    containers: impl IntoIterator<Item = &'c Container>,
    invocations: &[Invocation<K>],
) -> Vec<(String, K)> {
    let creating: Vec<&Invocation<K>> = invocations
        .iter()
        .filter(|invocation| creates_containers(&invocation.argv))
        .collect();
    let mut result = Vec::new();
    for container in containers {
        let by_name = creating
            .iter()
            .find(|invocation| requested_name(&invocation.argv) == Some(container.name.as_str()));
        if let Some(invocation) = by_name {
            result.push((container.id.clone(), invocation.owner));
            continue;
        }
        let Some(created) = container.created else {
            continue;
        };
        let mut owners = creating.iter().filter(|invocation| {
            let from = invocation
                .started
                .checked_sub(BEFORE)
                .unwrap_or(invocation.started);
            let to = invocation.last_seen + AFTER;
            from <= created && created <= to
        });
        let Some(first) = owners.next() else {
            continue;
        };
        if owners.all(|other| other.owner == first.owner) {
            result.push((container.id.clone(), first.owner));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContainerState;
    use std::time::UNIX_EPOCH;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn argv(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn container(id: &str, name: &str, created: u64) -> Container {
        Container {
            id: id.into(),
            name: name.into(),
            image: "img".into(),
            state: ContainerState::Running,
            exit_code: None,
            health: None,
            created: Some(at(created)),
            ports: Vec::new(),
            binds: Vec::new(),
            compose: None,
        }
    }

    fn invocation(owner: u32, line: &str, started: u64, last_seen: u64) -> Invocation<u32> {
        Invocation {
            owner,
            argv: argv(line),
            started: at(started),
            last_seen: at(last_seen),
        }
    }

    #[test]
    fn recognizes_cli_processes() {
        assert!(is_cli("docker.exe"));
        assert!(is_cli("C:\\Program Files\\Docker\\docker-compose.exe"));
        assert!(is_cli("podman"));
        assert!(!is_cli("dockerd-helper"));
    }

    #[test]
    fn detects_creating_subcommands() {
        assert!(creates_containers(&argv("docker run -it alpine")));
        assert!(creates_containers(&argv(
            "docker --context desktop compose up -d"
        )));
        assert!(creates_containers(&argv("docker container run alpine")));
        assert!(creates_containers(&argv("docker-compose -f x.yml up")));
        assert!(!creates_containers(&argv("docker ps -a")));
        assert!(!creates_containers(&argv("docker start web")));
        assert!(!creates_containers(&argv("docker compose logs -f")));
    }

    #[test]
    fn reads_requested_name() {
        assert_eq!(requested_name(&argv("docker run --name db pg")), Some("db"));
        assert_eq!(requested_name(&argv("docker run --name=db pg")), Some("db"));
        assert_eq!(requested_name(&argv("docker run pg")), None);
    }

    #[test]
    fn attributes_by_name_and_by_time() {
        let invocations = [
            invocation(1, "docker run --name db postgres", 100, 101),
            invocation(2, "docker run -it alpine", 200, 260),
            invocation(2, "docker ps", 300, 300),
        ];
        let containers = [
            container("a", "db", 9_999),
            container("b", "happy_turing", 201),
            container("c", "late", 400),
        ];
        let result = attribute(&containers, &invocations);
        assert_eq!(result, [("a".to_owned(), 1), ("b".to_owned(), 2)]);
    }

    #[test]
    fn ambiguous_owners_are_skipped() {
        let invocations = [
            invocation(1, "docker run alpine", 100, 110),
            invocation(2, "docker compose up", 105, 120),
        ];
        let containers = [container("a", "x", 108)];
        assert!(attribute(&containers, &invocations).is_empty());
    }
}
