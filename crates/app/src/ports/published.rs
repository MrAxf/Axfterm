//! Puertos publicados por contenedores.
//!
//! En el sistema, el puerto de un contenedor lo abre un relé de Docker (o
//! nadie visible, con la red de WSL en espejo o con `docker-proxy` como
//! root), que no desciende de ninguna terminal ni trabaja en ninguna
//! carpeta: por proceso no se puede atribuir. Aquí se parte de los
//! contenedores en marcha, que sí tienen proyecto (Compose, montajes o la
//! terminal que los lanzó), y cada puerto sustituye a los sockets que lo
//! reenvían.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};

use axf_containers::{Container, Engine};
use axf_ports::PortEntry;
use axf_workspace::ProjectId;

use super::PortRow;
use crate::model::PortOwner;

/// Puerto TCP de un contenedor en marcha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Published {
    /// Id del contenedor.
    pub(crate) id: String,
    /// Nombre completo, para las órdenes.
    pub(crate) name: String,
    /// Servicio de Compose o nombre.
    pub(crate) label: String,
    /// Stack de Compose o imagen.
    pub(crate) source: String,
    pub(crate) image: String,
    /// `Docker` o `Podman`.
    pub(crate) runtime: &'static str,
    pub(crate) project: Option<ProjectId>,
    /// Distro del engine, si corre en una.
    pub(crate) distro: Option<String>,
    pub(crate) port: u16,
    pub(crate) container_port: u16,
    address: IpAddr,
}

fn runtime(engine: &Engine) -> &'static str {
    if engine.cli().to_ascii_lowercase().contains("podman") {
        "Podman"
    } else {
        "Docker"
    }
}

/// IP del anfitrión de un puerto; vacía o ilegible es «todas».
fn host_address(ip: &str) -> IpAddr {
    ip.trim_matches(['[', ']'])
        .parse()
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

/// Puertos TCP de los contenedores en marcha. Con la integración de Docker
/// Desktop, Windows y la distro ven los mismos contenedores: cuentan una vez.
pub(super) fn collect<'a>(
    readings: impl IntoIterator<Item = (&'a Engine, &'a [Container])>,
    owner: impl Fn(&Container) -> Option<ProjectId>,
) -> Vec<Published> {
    let mut seen = HashSet::new();
    let mut published = Vec::new();
    for (engine, containers) in readings {
        for container in containers {
            if !container.state.is_active() || !seen.insert(container.id.as_str()) {
                continue;
            }
            let project = owner(container);
            for port in container.ports.iter().filter(|port| port.protocol == "tcp") {
                published.push(Published {
                    id: container.id.clone(),
                    name: container.name.clone(),
                    label: container.display_name().to_owned(),
                    source: container.compose.as_ref().map_or_else(
                        || container.image.clone(),
                        |compose| compose.project.clone(),
                    ),
                    image: container.image.clone(),
                    runtime: runtime(engine),
                    project,
                    distro: engine.distro().map(str::to_owned),
                    port: port.host_port,
                    container_port: port.container_port,
                    address: host_address(&port.host_ip),
                });
            }
        }
    }
    published
}

/// ¿Es `row` un socket que reenvía el puerto publicado? Un relé conocido o
/// un proceso sin proyecto del mismo sistema que el engine.
fn forwards(row: &PortRow, port: &Published) -> bool {
    row.container.is_none()
        && row.entry.port == port.port
        && (row.relay.is_some() || (row.owner.is_none() && row.distro == port.distro))
}

/// Pone una fila por puerto publicado en lugar de los sockets que lo
/// reenvían (o además, si no se ve ninguno).
pub(super) fn merge(rows: &mut Vec<PortRow>, published: Vec<Published>) {
    for port in published {
        let mut addresses = Vec::new();
        rows.retain(|row| {
            let replaced = forwards(row, &port);
            if replaced {
                addresses.extend(row.entry.addresses.iter().copied());
            }
            !replaced
        });
        if addresses.is_empty() {
            addresses.push(port.address);
        }
        addresses.sort_unstable();
        addresses.dedup();
        rows.push(PortRow {
            entry: PortEntry {
                port: port.port,
                pid: 0,
                addresses,
            },
            name: port.label.clone(),
            owner: port.project.map(|project| PortOwner { project, tab: None }),
            relay: None,
            distro: port.distro.clone(),
            container: Some(port),
            tab_title: None,
            project_name: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_containers::{ComposeInfo, ContainerState, PortBinding};

    fn docker() -> Engine {
        Engine::Local {
            cli: "docker".into(),
        }
    }

    fn container(id: &str, state: ContainerState, port: u16, protocol: &str) -> Container {
        Container {
            id: id.into(),
            name: format!("shop-{id}-1"),
            image: "nginx".into(),
            state,
            exit_code: None,
            health: None,
            created: None,
            ports: vec![PortBinding {
                host_port: port,
                container_port: 80,
                protocol: protocol.into(),
                host_ip: "0.0.0.0".into(),
            }],
            binds: Vec::new(),
            compose: Some(ComposeInfo {
                project: "shop".into(),
                service: id.into(),
                ..ComposeInfo::default()
            }),
        }
    }

    fn socket(port: u16, pid: u32, name: &str, address: &str) -> PortRow {
        PortRow {
            entry: PortEntry {
                port,
                pid,
                addresses: vec![address.parse().expect("ip")],
            },
            name: name.into(),
            owner: None,
            relay: axf_ports::system::relay(name),
            distro: None,
            container: None,
            tab_title: None,
            project_name: None,
        }
    }

    fn published(containers: &[Container]) -> Vec<Published> {
        let engine = docker();
        collect([(&engine, containers)], |_| Some(ProjectId::new(1)))
    }

    #[test]
    fn a_container_port_replaces_its_relays_and_takes_the_project() {
        let mut rows = vec![
            socket(8080, 10, "com.docker.backend.exe", "0.0.0.0"),
            socket(8080, 11, "wslrelay.exe", "::1"),
            socket(9000, 12, "com.docker.backend.exe", "0.0.0.0"),
        ];
        let web = container("web", ContainerState::Running, 8080, "tcp");
        merge(&mut rows, published(&[web]));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].entry.port, 9000);
        let row = &rows[1];
        assert_eq!((row.name.as_str(), row.entry.addresses.len()), ("web", 2));
        assert_eq!(
            row.owner.map(|owner| owner.project),
            Some(ProjectId::new(1))
        );
        assert!(!row.killable());
        assert_eq!(row.key(), "container/web:8080");
    }

    #[test]
    fn a_container_port_shows_without_any_visible_socket() {
        let mut rows = Vec::new();
        merge(
            &mut rows,
            published(&[container("db", ContainerState::Running, 5432, "tcp")]),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].entry.url("http"), "http://localhost:5432");
    }

    #[test]
    fn a_project_process_on_the_same_port_is_kept() {
        let mut node = socket(8080, 20, "node.exe", "127.0.0.1");
        node.owner = Some(PortOwner {
            project: ProjectId::new(2),
            tab: None,
        });
        let mut rows = vec![node];
        merge(
            &mut rows,
            published(&[container("web", ContainerState::Running, 8080, "tcp")]),
        );
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn stopped_udp_and_repeated_containers_do_not_count() {
        let running = container("web", ContainerState::Running, 8080, "tcp");
        let list = [
            running.clone(),
            container("old", ContainerState::Exited, 8081, "tcp"),
            container("dns", ContainerState::Running, 53, "udp"),
        ];
        let engine = docker();
        let wsl = Engine::Wsl {
            distro: "Ubuntu".into(),
            cli: "podman".into(),
        };
        let again = [running];
        let found = collect([(&engine, &list[..]), (&wsl, &again[..])], |_| None);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].port, found[0].runtime), (8080, "Docker"));
    }
}
