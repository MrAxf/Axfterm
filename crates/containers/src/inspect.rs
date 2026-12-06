//! Lista de contenedores: `ps -a -q` para los ids y un solo `inspect` para
//! todos. El JSON de Docker y el de Podman comparten los campos que se usan.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::cli::{self, CliError, QUERY_TIMEOUT};
use crate::model::{ComposeInfo, Container, ContainerState, PortBinding};
use crate::{Engine, parse_rfc3339};

/// Labels de Compose.
const LABEL_PROJECT: &str = "com.docker.compose.project";
const LABEL_SERVICE: &str = "com.docker.compose.service";
const LABEL_WORKING_DIR: &str = "com.docker.compose.project.working_dir";
const LABEL_CONFIG_FILES: &str = "com.docker.compose.project.config_files";
/// Podman Compose usa sus propios nombres.
const PODMAN_LABEL_PROJECT: &str = "io.podman.compose.project";
const PODMAN_LABEL_SERVICE: &str = "io.podman.compose.service";

/// Lee todos los contenedores del engine (bloquea).
pub fn list(engine: &Engine) -> Result<Vec<Container>, CliError> {
    let ids = cli::run(engine, &["ps", "-a", "-q", "--no-trunc"], QUERY_TIMEOUT)?;
    let ids: Vec<&str> = ids
        .lines()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["inspect", "--type", "container"];
    args.extend(ids.iter().copied());
    match cli::run(engine, &args, QUERY_TIMEOUT) {
        Ok(json) => parse(&json),
        // Un contenedor borrado entre `ps` e `inspect` hace fallar la orden
        // entera; el siguiente refresco ya no lo verá.
        Err(CliError::Failed(detail)) if detail.to_lowercase().contains("no such") => {
            Ok(Vec::new())
        }
        Err(error) => Err(error),
    }
}

/// Convierte la salida de `inspect` en contenedores.
pub fn parse(json: &str) -> Result<Vec<Container>, CliError> {
    let raw: Vec<RawContainer> = serde_json::from_str(json.trim())
        .map_err(|error| CliError::Failed(format!("respuesta inesperada del CLI: {error}")))?;
    Ok(raw.into_iter().map(RawContainer::into_container).collect())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawContainer {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    created: String,
    #[serde(default)]
    state: RawState,
    #[serde(default)]
    config: RawConfig,
    /// Podman: imagen legible fuera de `Config`.
    #[serde(default)]
    image_name: Option<String>,
    #[serde(default)]
    mounts: Vec<RawMount>,
    #[serde(default)]
    network_settings: RawNetwork,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawState {
    #[serde(default)]
    status: String,
    #[serde(default)]
    exit_code: Option<i64>,
    #[serde(default)]
    health: Option<RawHealth>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawHealth {
    #[serde(default)]
    status: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawConfig {
    #[serde(default)]
    image: String,
    #[serde(default)]
    labels: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawMount {
    #[serde(default, rename = "Type")]
    kind: String,
    #[serde(default)]
    source: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawNetwork {
    #[serde(default)]
    ports: Option<BTreeMap<String, Option<Vec<RawPort>>>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPort {
    #[serde(default)]
    host_ip: String,
    #[serde(default)]
    host_port: String,
}

impl RawContainer {
    fn into_container(self) -> Container {
        let labels = self.config.labels.unwrap_or_default();
        let state = ContainerState::from_status(&self.state.status);
        let image = if self.config.image.is_empty() {
            self.image_name.unwrap_or_default()
        } else {
            self.config.image
        };
        Container {
            name: self.name.trim_start_matches('/').to_owned(),
            image,
            state,
            exit_code: self.state.exit_code,
            // Un contenedor detenido conserva la última salud («unhealthy»),
            // que ya no significa nada.
            health: self
                .state
                .health
                .map(|health| health.status)
                .filter(|status| !status.is_empty() && status != "none")
                .filter(|_| state.is_active()),
            created: parse_rfc3339(&self.created),
            ports: ports(self.network_settings.ports.unwrap_or_default()),
            binds: self
                .mounts
                .into_iter()
                .filter(|mount| mount.kind == "bind" && !mount.source.is_empty())
                .map(|mount| mount.source)
                .collect(),
            compose: compose(&labels),
            id: self.id,
        }
    }
}

fn ports(raw: BTreeMap<String, Option<Vec<RawPort>>>) -> Vec<PortBinding> {
    let mut seen = BTreeSet::new();
    let mut ports = Vec::new();
    for (key, bindings) in raw {
        let (container_port, protocol) = key.split_once('/').unwrap_or((key.as_str(), "tcp"));
        let Ok(container_port) = container_port.parse::<u16>() else {
            continue;
        };
        for binding in bindings.unwrap_or_default() {
            let Ok(host_port) = binding.host_port.parse::<u16>() else {
                continue;
            };
            // Docker publica el mismo puerto en 0.0.0.0 y en ::.
            if seen.insert((host_port, protocol.to_owned())) {
                ports.push(PortBinding {
                    host_port,
                    container_port,
                    protocol: protocol.to_owned(),
                    host_ip: binding.host_ip,
                });
            }
        }
    }
    ports.sort();
    ports
}

fn compose(labels: &BTreeMap<String, String>) -> Option<ComposeInfo> {
    let project = labels
        .get(LABEL_PROJECT)
        .or_else(|| labels.get(PODMAN_LABEL_PROJECT))?
        .clone();
    let service = labels
        .get(LABEL_SERVICE)
        .or_else(|| labels.get(PODMAN_LABEL_SERVICE))
        .cloned()
        .unwrap_or_default();
    Some(ComposeInfo {
        project,
        service,
        working_dir: labels
            .get(LABEL_WORKING_DIR)
            .filter(|dir| !dir.is_empty())
            .cloned(),
        config_files: labels
            .get(LABEL_CONFIG_FILES)
            .map(|files| {
                files
                    .split(',')
                    .map(str::trim)
                    .filter(|file| !file.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests;
