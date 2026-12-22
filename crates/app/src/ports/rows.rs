//! Filas de la sección: datos de un puerto, en qué coincide con el filtro y
//! los grupos de «Todos».

use std::collections::HashSet;

use axf_ports::{PortEntry, system};
use axf_workspace::ProjectId;

use super::published::Published;
use crate::model::PortOwner;

/// Un puerto visible con lo que se sabe de su proceso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PortRow {
    pub(crate) entry: PortEntry,
    /// Ejecutable del proceso dueño (o `pid N` si el escaneo aún no lo vio).
    pub(crate) name: String,
    pub(crate) owner: Option<PortOwner>,
    /// `WSL`, `Docker`…: el proceso solo reenvía el puerto.
    pub(crate) relay: Option<&'static str>,
    /// Distro WSL en la que escucha (el pid es de Linux).
    pub(crate) distro: Option<String>,
    /// Contenedor que publica el puerto (sin proceso propio: `pid` es 0).
    pub(crate) container: Option<Published>,
    /// Título de la pestaña de la que desciende el proceso.
    pub(crate) tab_title: Option<String>,
    /// Nombre del proyecto dueño.
    pub(crate) project_name: Option<String>,
}

impl PortRow {
    /// Clave estable de la fila: `pid:puerto`, con la distro delante si es
    /// de WSL (los pids de Linux y de Windows pueden coincidir), o
    /// `container/id:puerto`.
    pub(crate) fn key(&self) -> String {
        if let Some(container) = &self.container {
            return format!("container/{}:{}", container.id, self.entry.port);
        }
        match &self.distro {
            Some(distro) => format!("wsl/{distro}/{}", self.entry.key()),
            None => self.entry.key(),
        }
    }

    /// `:3000 · node.exe`, para avisos y confirmaciones.
    pub(super) fn label(&self) -> String {
        format!(":{} · {}", self.entry.port, self.name)
    }

    /// Se puede cerrar desde aquí: ni pid reservado ni relé.
    pub(crate) fn killable(&self) -> bool {
        self.relay.is_none()
            && self.container.is_none()
            && match self.distro {
                Some(_) => self.entry.pid > 1,
                None => !system::is_reserved_pid(self.entry.pid),
            }
    }
}

impl PortRow {
    /// ¿Coincide con la consulta (normalizada)? Busca en puerto, proceso,
    /// pid, terminal, distro, relé, contenedor y proyecto.
    pub(super) fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let container = self.container.as_ref();
        let own = [
            format!(":{}", self.entry.port),
            self.name.clone(),
            match self.entry.pid {
                0 => String::new(),
                pid => format!("pid {pid}"),
            },
        ];
        own.iter()
            .map(String::as_str)
            .chain(self.tab_title.as_deref())
            .chain(self.project_name.as_deref())
            .chain(self.distro.as_deref())
            .chain(self.relay)
            .chain(container.map(|container| container.source.as_str()))
            .chain(container.map(|container| container.image.as_str()))
            .chain(container.map(|container| container.name.as_str()))
            .chain(container.map(|container| container.runtime))
            .any(|text| axf_files::name_matches(text, query))
    }
}

/// Grupo de «Todos».
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Group {
    /// El proyecto actual.
    Own,
    Others,
    None,
}

impl Group {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Own => "group:own",
            Self::Others => "group:others",
            Self::None => "group:none",
        }
    }
}

/// Fila visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Group {
        group: Group,
        count: usize,
        expanded: bool,
    },
    Port(Box<PortRow>),
}

impl Item {
    pub(super) fn key(&self) -> String {
        match self {
            Self::Group { group, .. } => group.key().to_owned(),
            Self::Port(row) => row.key(),
        }
    }
}

/// Filas de «Todos», agrupadas; los grupos vacíos no salen.
pub(super) fn grouped(
    rows: Vec<PortRow>,
    project: ProjectId,
    collapsed: &HashSet<Group>,
) -> Vec<Item> {
    let mut groups = [
        (Group::Own, Vec::new()),
        (Group::Others, Vec::new()),
        (Group::None, Vec::new()),
    ];
    for row in rows {
        let index = match row.owner {
            Some(owner) if owner.project == project => 0,
            Some(_) => 1,
            None => 2,
        };
        groups[index].1.push(row);
    }
    let mut items = Vec::new();
    for (group, rows) in groups {
        if rows.is_empty() {
            continue;
        }
        let expanded = !collapsed.contains(&group);
        items.push(Item::Group {
            group,
            count: rows.len(),
            expanded,
        });
        if expanded {
            items.extend(rows.into_iter().map(|row| Item::Port(Box::new(row))));
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn row(port: u16, name: &str, project: Option<u64>) -> PortRow {
        PortRow {
            entry: PortEntry {
                port,
                pid: 100,
                addresses: vec![Ipv4Addr::LOCALHOST.into()],
            },
            name: name.into(),
            owner: project.map(|id| PortOwner {
                project: ProjectId::new(id),
                tab: None,
            }),
            relay: None,
            distro: None,
            container: None,
            tab_title: Some("Dev Server".into()),
            project_name: None,
        }
    }

    #[test]
    fn groups_skip_empty_ones_and_fold() {
        let rows = vec![row(1, "a", Some(1)), row(2, "b", None), row(3, "c", None)];
        let open = grouped(rows.clone(), ProjectId::new(1), &HashSet::new());
        assert_eq!(open.len(), 5);
        let folded = grouped(rows, ProjectId::new(1), &HashSet::from([Group::None]));
        assert_eq!(
            folded.last(),
            Some(&Item::Group {
                group: Group::None,
                count: 2,
                expanded: false
            })
        );
        assert_eq!(folded.len(), 3);
    }

    #[test]
    fn the_filter_looks_at_port_process_pid_and_terminal() {
        let row = row(3000, "node.exe", None);
        for query in ["", "300", ":3000", "node", "pid 100", "dev serv"] {
            assert!(row.matches(query), "{query}");
        }
        assert!(!row.matches("python"));
    }
}
