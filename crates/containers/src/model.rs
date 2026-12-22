//! Contenedor tal como lo muestra la UI.

use std::time::SystemTime;

/// Estado de un contenedor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerState {
    /// En marcha.
    Running,
    /// Pausado.
    Paused,
    /// Reiniciándose (política `restart`).
    Restarting,
    /// Creado sin arrancar.
    Created,
    /// Detenido.
    Exited,
    /// Muerto (no se pudo detener del todo).
    Dead,
    /// Borrándose.
    Removing,
    /// Estado que esta build no conoce.
    Other,
}

/// `State.Status` → estado. Tabla compartida por Docker y Podman.
const STATES: &[(&str, ContainerState)] = &[
    ("running", ContainerState::Running),
    ("paused", ContainerState::Paused),
    ("restarting", ContainerState::Restarting),
    ("created", ContainerState::Created),
    ("configured", ContainerState::Created),
    ("initialized", ContainerState::Created),
    ("exited", ContainerState::Exited),
    ("stopped", ContainerState::Exited),
    ("dead", ContainerState::Dead),
    ("removing", ContainerState::Removing),
];

impl ContainerState {
    /// Estado desde el texto del CLI.
    pub fn from_status(status: &str) -> Self {
        let status = status.trim().to_ascii_lowercase();
        STATES
            .iter()
            .find(|(name, _)| *name == status)
            .map_or(Self::Other, |(_, state)| *state)
    }

    /// Ocupa recursos: cuenta como «en marcha» en los totales.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::Paused | Self::Restarting)
    }

    /// Etiqueta corta en español.
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "en marcha",
            Self::Paused => "en pausa",
            Self::Restarting => "reiniciando",
            Self::Created => "creado",
            Self::Exited => "detenido",
            Self::Dead => "muerto",
            Self::Removing => "borrándose",
            Self::Other => "desconocido",
        }
    }
}

/// Puerto publicado en el anfitrión.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PortBinding {
    /// Puerto del anfitrión.
    pub host_port: u16,
    /// Puerto dentro del contenedor.
    pub container_port: u16,
    /// `tcp` o `udp`.
    pub protocol: String,
    /// IP del anfitrión (`0.0.0.0`, `::`, `127.0.0.1`…).
    pub host_ip: String,
}

impl PortBinding {
    /// URL local para abrir en el navegador (solo TCP).
    pub fn url(&self) -> Option<String> {
        if self.protocol != "tcp" {
            return None;
        }
        let host = match self.host_ip.as_str() {
            "" | "0.0.0.0" | "::" | "[::]" => "localhost",
            ip if ip.contains(':') => return Some(format!("http://[{ip}]:{}", self.host_port)),
            ip => ip,
        };
        Some(format!("http://{host}:{}", self.host_port))
    }

    /// `8080→80` (con `/udp` si no es TCP).
    pub fn label(&self) -> String {
        let suffix = if self.protocol == "tcp" {
            String::new()
        } else {
            format!("/{}", self.protocol)
        };
        format!("{}→{}{suffix}", self.host_port, self.container_port)
    }
}

/// Labels de Docker Compose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeInfo {
    /// `com.docker.compose.project`.
    pub project: String,
    /// `com.docker.compose.service`.
    pub service: String,
    /// `com.docker.compose.project.working_dir`: carpeta desde la que se
    /// ejecutó Compose.
    pub working_dir: Option<String>,
    /// `com.docker.compose.project.config_files`.
    pub config_files: Vec<String>,
}

/// Contenedor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    /// Id completo.
    pub id: String,
    /// Nombre sin `/` inicial.
    pub name: String,
    /// Imagen.
    pub image: String,
    /// Estado.
    pub state: ContainerState,
    /// Código de salida si está detenido.
    pub exit_code: Option<i64>,
    /// Salud (`healthy`, `unhealthy`, `starting`) si tiene healthcheck.
    pub health: Option<String>,
    /// Momento de creación.
    pub created: Option<SystemTime>,
    /// Puertos publicados, sin duplicados IPv4/IPv6.
    pub ports: Vec<PortBinding>,
    /// Orígenes de los bind mounts.
    pub binds: Vec<String>,
    /// Labels de Compose, si los tiene.
    pub compose: Option<ComposeInfo>,
}

/// Códigos de salida de una parada pedida (`docker stop`, Ctrl+C), que no
/// cuentan como caída.
const STOP_EXIT_CODES: &[i64] = &[0, 130, 137, 143];

impl Container {
    /// ¿Se ha caído? Muerto, en bucle de reinicio, con el healthcheck en
    /// rojo o detenido con un código de error.
    pub fn is_failing(&self) -> bool {
        match self.state {
            ContainerState::Dead | ContainerState::Restarting => true,
            ContainerState::Exited => self
                .exit_code
                .is_some_and(|code| !STOP_EXIT_CODES.contains(&code)),
            _ => self.health.as_deref() == Some("unhealthy"),
        }
    }

    /// Id corto (12 caracteres), como en `docker ps`.
    pub fn short_id(&self) -> &str {
        self.id.get(..12).unwrap_or(&self.id)
    }

    /// Nombre a mostrar: el servicio dentro de un stack, si no el nombre.
    pub fn display_name(&self) -> &str {
        match &self.compose {
            Some(compose) if !compose.service.is_empty() => &compose.service,
            _ => &self.name,
        }
    }

    /// Detalle de estado: «detenido (1)», «en marcha · unhealthy»…
    pub fn status_text(&self) -> String {
        let mut text = self.state.label().to_owned();
        if matches!(self.state, ContainerState::Exited | ContainerState::Dead)
            && let Some(code) = self.exit_code
        {
            text.push_str(&format!(" ({code})"));
        }
        if let Some(health) = &self.health {
            text.push_str(" · ");
            text.push_str(health);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failing_means_dead_looping_unhealthy_or_error_exit() {
        let base = Container {
            id: "abc".into(),
            name: "web".into(),
            image: "nginx".into(),
            state: ContainerState::Running,
            exit_code: None,
            health: None,
            created: None,
            ports: Vec::new(),
            binds: Vec::new(),
            compose: None,
        };
        let with = |state, exit_code: Option<i64>, health: Option<&str>| Container {
            state,
            exit_code,
            health: health.map(str::to_owned),
            ..base.clone()
        };
        assert!(!base.is_failing());
        assert!(with(ContainerState::Running, None, Some("unhealthy")).is_failing());
        assert!(with(ContainerState::Dead, None, None).is_failing());
        assert!(with(ContainerState::Restarting, None, None).is_failing());
        assert!(with(ContainerState::Exited, Some(1), None).is_failing());
        assert!(!with(ContainerState::Exited, Some(0), None).is_failing());
        assert!(!with(ContainerState::Exited, Some(137), None).is_failing());
        assert!(!with(ContainerState::Created, None, None).is_failing());
    }

    #[test]
    fn states_come_from_table() {
        assert_eq!(
            ContainerState::from_status("Running"),
            ContainerState::Running
        );
        assert_eq!(
            ContainerState::from_status("stopped"),
            ContainerState::Exited
        );
        assert_eq!(ContainerState::from_status("??"), ContainerState::Other);
        assert!(ContainerState::Paused.is_active());
        assert!(!ContainerState::Exited.is_active());
    }

    #[test]
    fn port_urls_map_wildcards_to_localhost() {
        let port = |ip: &str, protocol: &str| PortBinding {
            host_port: 8080,
            container_port: 80,
            protocol: protocol.into(),
            host_ip: ip.into(),
        };
        assert_eq!(
            port("0.0.0.0", "tcp").url().as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(
            port("::", "tcp").url().as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(
            port("127.0.0.1", "tcp").url().as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(port("0.0.0.0", "udp").url(), None);
        assert_eq!(port("0.0.0.0", "udp").label(), "8080→80/udp");
    }
}
