use super::*;

/// `docker inspect` de Docker Desktop (recortado): stack de Compose con
/// puertos en IPv4 e IPv6 y un bind mount.
const DOCKER_DESKTOP: &str = r#"[
  {
    "Id": "4f1c2b3a5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f7081",
    "Created": "2024-05-01T10:20:30.123456789Z",
    "State": {
      "Status": "running",
      "Running": true,
      "ExitCode": 0,
      "Health": { "Status": "healthy", "FailingStreak": 0 }
    },
    "Name": "/shop-web-1",
    "Mounts": [
      { "Type": "bind", "Source": "C:\\Proyectos\\shop\\src", "Destination": "/app/src" },
      { "Type": "volume", "Name": "shop_data", "Source": "/var/lib/docker/volumes/shop_data/_data", "Destination": "/data" }
    ],
    "Config": {
      "Image": "shop-web",
      "Labels": {
        "com.docker.compose.project": "shop",
        "com.docker.compose.service": "web",
        "com.docker.compose.project.working_dir": "C:\\Proyectos\\shop",
        "com.docker.compose.project.config_files": "C:\\Proyectos\\shop\\compose.yaml,C:\\Proyectos\\shop\\compose.override.yaml"
      }
    },
    "NetworkSettings": {
      "Ports": {
        "80/tcp": [
          { "HostIp": "0.0.0.0", "HostPort": "8080" },
          { "HostIp": "::", "HostPort": "8080" }
        ],
        "443/tcp": null,
        "53/udp": [ { "HostIp": "127.0.0.1", "HostPort": "5353" } ]
      }
    }
  },
  {
    "Id": "aa11",
    "Created": "2024-05-02T00:00:00Z",
    "State": { "Status": "exited", "ExitCode": 137, "Health": { "Status": "unhealthy" } },
    "Name": "/scratch",
    "Mounts": [],
    "Config": { "Image": "alpine:3", "Labels": null },
    "NetworkSettings": { "Ports": {} }
  }
]"#;

/// `podman inspect` (recortado): nombre sin barra, `ImageName`, desfase
/// horario y labels de podman-compose.
const PODMAN: &str = r#"[
  {
    "Id": "bb22",
    "Created": "2024-05-01T12:20:30.5+02:00",
    "ImageName": "docker.io/library/redis:7",
    "State": { "Status": "running", "Health": { "Status": "" } },
    "Name": "cache",
    "Config": {
      "Labels": {
        "io.podman.compose.project": "shop",
        "io.podman.compose.service": "cache"
      }
    },
    "Mounts": [ { "Type": "bind", "Source": "/home/ana/shop/redis.conf" } ],
    "NetworkSettings": { "Ports": { "6379/tcp": [ { "HostIp": "", "HostPort": "6379" } ] } }
  }
]"#;

#[test]
fn parses_docker_desktop_compose_container() {
    let containers = parse(DOCKER_DESKTOP).unwrap_or_default();
    assert_eq!(containers.len(), 2);
    let web = &containers[0];
    assert_eq!(web.name, "shop-web-1");
    assert_eq!(web.short_id(), "4f1c2b3a5d6e");
    assert_eq!(web.display_name(), "web");
    assert_eq!(web.state, ContainerState::Running);
    assert_eq!(web.health.as_deref(), Some("healthy"));
    assert!(web.created.is_some());
    assert_eq!(web.binds, ["C:\\Proyectos\\shop\\src"]);
    let compose = web.compose.clone().unwrap_or_default();
    assert_eq!(compose.project, "shop");
    assert_eq!(compose.working_dir.as_deref(), Some("C:\\Proyectos\\shop"));
    assert_eq!(compose.config_files.len(), 2);
    let labels: Vec<String> = web.ports.iter().map(PortBinding::label).collect();
    assert_eq!(labels, ["5353→53/udp", "8080→80"]);
}

#[test]
fn parses_stopped_container_without_labels() {
    let containers = parse(DOCKER_DESKTOP).unwrap_or_default();
    let scratch = &containers[1];
    assert_eq!(scratch.state, ContainerState::Exited);
    assert_eq!(scratch.status_text(), "detenido (137)");
    assert!(scratch.compose.is_none());
    assert!(scratch.ports.is_empty());
    assert_eq!(scratch.short_id(), "aa11");
}

#[test]
fn parses_podman_output() {
    let containers = parse(PODMAN).unwrap_or_default();
    let cache = &containers[0];
    assert_eq!(cache.name, "cache");
    assert_eq!(cache.image, "docker.io/library/redis:7");
    assert_eq!(cache.health, None);
    assert_eq!(
        cache.compose.as_ref().map(|c| c.service.as_str()),
        Some("cache")
    );
    assert_eq!(
        cache.ports[0].url().as_deref(),
        Some("http://localhost:6379")
    );
    assert_eq!(cache.created, parse_rfc3339("2024-05-01T10:20:30.5Z"));
}

#[test]
fn invalid_json_is_a_failure() {
    assert!(matches!(parse("no es json"), Err(CliError::Failed(_))));
}

#[test]
#[ignore = "necesita un engine de contenedores en marcha"]
fn lists_local_engine() {
    let engine = Engine::Local {
        cli: "docker".into(),
    };
    let containers = list(&engine).expect("lista");
    assert!(containers.iter().all(|container| !container.id.is_empty()));
}
