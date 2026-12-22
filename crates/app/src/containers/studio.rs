//! Studio: contenedores de muestra, sin llamar al CLI.

use axf_containers::{CliError, ComposeInfo, Container, ContainerState, PortBinding};
use axf_ui::gpui::{Context, Window};

use super::{ContainersView, Load, RowAction};
use crate::right_dock::filter;

/// Estado de la sección en una escena.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioContainers {
    /// Los del proyecto, con uno caído.
    Project,
    /// Todos, con una fila como bajo el ratón.
    All,
    /// Todo el Compose en marcha.
    Running,
    /// Eliminación por confirmar.
    Remove,
    Filter,
    /// Docker parado.
    Down,
}

/// Contenedores de muestra: el stack `shop`, en la carpeta `root`, y otros
/// ajenos.
pub(crate) fn studio_containers(root: &str) -> Vec<Container> {
    let port = |host_port, container_port| PortBinding {
        host_port,
        container_port,
        protocol: "tcp".to_owned(),
        host_ip: "0.0.0.0".to_owned(),
    };
    let container =
        |stack: Option<(&str, &str)>, name: &str, image: &str, state, ports| Container {
            id: format!("studio-{name}"),
            name: name.to_owned(),
            image: image.to_owned(),
            state,
            exit_code: None,
            health: None,
            created: None,
            ports,
            binds: Vec::new(),
            compose: stack.map(|(project, dir)| ComposeInfo {
                project: project.to_owned(),
                service: name.to_owned(),
                working_dir: Some(dir.to_owned()),
                config_files: Vec::new(),
            }),
        };
    let shop = Some(("shop", root));
    let blog = Some(("blog", "/otra/carpeta"));
    let running = ContainerState::Running;
    let mut worker = container(
        shop,
        "worker",
        "shop/worker:dev",
        ContainerState::Exited,
        Vec::new(),
    );
    worker.exit_code = Some(1);
    let mut db = container(
        shop,
        "db",
        "postgres:17-alpine",
        running,
        vec![port(5432, 5432)],
    );
    db.health = Some("healthy".to_owned());
    vec![
        container(
            shop,
            "web",
            "nginx:1.29",
            running,
            vec![port(8080, 80), port(8443, 443)],
        ),
        db,
        worker,
        container(shop, "cache", "redis:8", ContainerState::Paused, Vec::new()),
        container(blog, "ghost", "ghost:6", ContainerState::Exited, Vec::new()),
        container(
            None,
            "portainer",
            "portainer/portainer-ce:lts",
            running,
            vec![port(9443, 9443)],
        ),
    ]
}

impl ContainersView {
    /// Pone la sección en `state`, partiendo de cero.
    pub(crate) fn studio_show(
        &mut self,
        state: StudioContainers,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.frozen = true;
        self.stop_poll();
        self.confirm = None;
        self.menu = None;
        self.show_all = matches!(state, StudioContainers::All);
        self.compose_file = Some("compose.yaml");
        self.load = if matches!(state, StudioContainers::Down) {
            Load::Unavailable(CliError::DaemonDown(
                "failed to connect to the docker API".to_owned(),
            ))
        } else {
            Load::Ready
        };
        let root = self
            .project
            .and_then(|project| self.model.read(cx).workspace.project(project))
            .map(|project| project.root.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.containers = studio_containers(&root);
        if matches!(state, StudioContainers::Running) {
            for container in &mut self.containers {
                container.state = ContainerState::Running;
                container.exit_code = None;
            }
        }
        filter::clear(self, window, cx);
        self.hovered = None;
        self.rebuild(cx);
        self.cursor = Some("studio-web".to_owned());
        self.focus_list(window, cx);
        match state {
            StudioContainers::All => {
                self.hovered = self
                    .rows
                    .iter()
                    .position(|row| row.key(&self.shown) == "studio-db");
            }
            StudioContainers::Remove => self.run_on_cursor(RowAction::Remove, window, cx),
            StudioContainers::Filter => filter::open(self, Some("post"), window, cx),
            StudioContainers::Project | StudioContainers::Running | StudioContainers::Down => {}
        }
        cx.notify();
    }
}
