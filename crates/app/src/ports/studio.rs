//! Studio: puertos de muestra, sin leer los del equipo.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axf_ports::{PortEntry, system};
use axf_ui::gpui::{Context, Window};
use axf_workspace::ProjectId;

use super::{Item, Load, PortRow, PortsView, RowAction};
use crate::containers::studio_containers;
use crate::model::PortOwner;
use crate::right_dock::filter;

/// Estado de la sección en una escena.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioPorts {
    /// Los del proyecto, con los de sus contenedores.
    Project,
    /// Todos, con una fila como bajo el ratón.
    All,
    /// Cierre de un proceso por confirmar.
    Kill,
    /// Filtro con coincidencias.
    Filter,
    /// Filtro sin coincidencias en el proyecto.
    NoMatches,
    Loading,
}

const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const LOCAL_V6: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);
const ANY: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

impl PortsView {
    /// Pone la sección en `state`, partiendo de cero.
    pub(crate) fn studio_show(
        &mut self,
        state: StudioPorts,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.sample = Some(self.studio_rows(cx));
        self.stop_poll();
        self.confirm = None;
        self.menu = None;
        self.show_all = matches!(state, StudioPorts::All);
        self.load = if matches!(state, StudioPorts::Loading) {
            Load::Loading
        } else {
            Load::Ready
        };
        let engine = self
            .project
            .and_then(|project| self.model.read(cx).container_engine(project));
        if let (Some(engine), Some(root)) = (engine, self.studio_root(cx)) {
            self.containers = vec![(engine, studio_containers(&root))];
        }
        filter::clear(self, window, cx);
        self.hovered = None;
        self.rebuild(cx);
        let port = |view: &Self, port: u16| {
            view.items
                .iter()
                .position(|item| matches!(item, Item::Port(row) if row.entry.port == port))
        };
        self.cursor = port(self, 3000).map(|index| self.items[index].key());
        self.focus_list(window, cx);
        match state {
            StudioPorts::Project | StudioPorts::Loading => {}
            StudioPorts::All => self.hovered = port(self, 5173),
            StudioPorts::Kill => self.run_on_cursor(RowAction::Kill, window, cx),
            StudioPorts::Filter => filter::open(self, Some("node"), window, cx),
            StudioPorts::NoMatches => filter::open(self, Some("portainer"), window, cx),
        }
        cx.notify();
    }

    fn studio_root(&self, cx: &Context<'_, Self>) -> Option<String> {
        let model = self.model.read(cx);
        let project = model.workspace.project(self.project?)?;
        Some(project.root.to_string_lossy().into_owned())
    }

    /// Sockets de muestra; los de Docker salen sin dueño, como en Windows.
    fn studio_rows(&self, cx: &Context<'_, Self>) -> Vec<PortRow> {
        let model = self.model.read(cx);
        let tab = model
            .workspace
            .tabs()
            .find(|(_, tab)| Some(tab.project_id) == self.project)
            .map(|(id, _)| id);
        let own = self.project.map(|project| PortOwner { project, tab });
        let folder = self.project.map(|project| PortOwner { project, tab: None });
        let other: Option<ProjectId> = model
            .workspace
            .projects()
            .iter()
            .map(|project| project.id)
            .find(|id| Some(*id) != self.project);
        let other = other.map(|project| PortOwner { project, tab: None });
        let row =
            |port, pid, name: &str, addresses: &[IpAddr], owner, distro: Option<&str>| PortRow {
                entry: PortEntry {
                    port,
                    pid,
                    addresses: addresses.to_vec(),
                },
                name: name.to_owned(),
                owner,
                relay: system::relay(name),
                distro: distro.map(str::to_owned),
                container: None,
                tab_title: None,
                project_name: None,
            };
        vec![
            row(3000, 18_244, "node.exe", &[ANY], own, None),
            row(5173, 20_912, "node.exe", &[LOCAL, LOCAL_V6], other, None),
            row(8000, 4_312, "python3", &[LOCAL], folder, Some("Ubuntu")),
            row(8080, 9_020, "com.docker.backend.exe", &[ANY], None, None),
            row(8080, 9_144, "wslrelay.exe", &[LOCAL_V6], None, None),
            row(5432, 9_020, "com.docker.backend.exe", &[ANY], None, None),
            row(9229, 18_244, "node.exe", &[LOCAL], own, None),
            row(7680, 6_120, "steam.exe", &[ANY], None, None),
            row(9443, 9_020, "com.docker.backend.exe", &[LOCAL], None, None),
        ]
    }
}
