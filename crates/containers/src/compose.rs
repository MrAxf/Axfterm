//! Fichero Compose en la raíz del proyecto, para «Compose up/down».

use axf_files::{EntryKind, ListOptions, ProjectLocation};

/// Nombres que `docker compose` busca por defecto, en su orden.
pub const COMPOSE_FILES: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

/// Primer fichero Compose de una lista de nombres.
pub fn find_in<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    let names: Vec<&str> = names.into_iter().collect();
    COMPOSE_FILES
        .iter()
        .copied()
        .find(|candidate| names.contains(candidate))
}

/// Fichero Compose en la raíz del proyecto (bloquea: disco o `wsl.exe`).
pub fn detect(location: &ProjectLocation) -> Option<&'static str> {
    let options = ListOptions {
        show_hidden: true,
        respect_gitignore: false,
        ..ListOptions::default()
    };
    let entries = location.list("", &options).ok()?;
    find_in(
        entries
            .iter()
            .filter(|entry| entry.kind != EntryKind::Dir)
            .map(|entry| entry.name.as_str()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_compose_yaml_like_docker() {
        assert_eq!(
            find_in(["docker-compose.yml", "compose.yaml", "README.md"]),
            Some("compose.yaml")
        );
        assert_eq!(find_in(["docker-compose.yml"]), Some("docker-compose.yml"));
        assert_eq!(find_in(["Dockerfile"]), None);
    }
}
