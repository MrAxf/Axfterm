//! Filas del árbol de contenedores: stacks de Compose (plegables) con sus
//! servicios y, después, los contenedores sueltos. Dentro de cada grupo, los
//! activos van primero.

use std::collections::{BTreeMap, BTreeSet};

use crate::Container;

/// Fila visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// Stack de Compose.
    Stack {
        /// Nombre del proyecto Compose.
        name: String,
        /// Contenedores activos.
        active: usize,
        /// Contenedores del stack (visibles o no).
        total: usize,
        /// Desplegado.
        expanded: bool,
    },
    /// Contenedor: índice en la lista de entrada.
    Container {
        /// Índice en la lista de entrada.
        index: usize,
        /// Sangría (1 dentro de un stack).
        depth: usize,
    },
}

impl Row {
    /// Clave estable para el cursor: `stack:<nombre>` o el id.
    pub fn key(&self, containers: &[Container]) -> String {
        match self {
            Self::Stack { name, .. } => format!("stack:{name}"),
            Self::Container { index, .. } => containers
                .get(*index)
                .map(|container| container.id.clone())
                .unwrap_or_default(),
        }
    }
}

/// Construye las filas. `collapsed` son los stacks plegados.
pub fn rows(
    containers: &[Container],
    collapsed: &BTreeSet<String>,
    show_stopped: bool,
) -> Vec<Row> {
    let mut stacks: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut loose = Vec::new();
    for (index, container) in containers.iter().enumerate() {
        match &container.compose {
            Some(compose) => stacks
                .entry(compose.project.as_str())
                .or_default()
                .push(index),
            None => loose.push(index),
        }
    }
    let visible = |index: &usize| show_stopped || containers[*index].state.is_active();
    let order = |list: &mut Vec<usize>| {
        list.sort_by(|a, b| {
            let (a, b) = (&containers[*a], &containers[*b]);
            b.state
                .is_active()
                .cmp(&a.state.is_active())
                .then_with(|| a.display_name().cmp(b.display_name()))
                .then_with(|| a.name.cmp(&b.name))
        });
    };

    let mut rows = Vec::new();
    for (name, mut members) in stacks {
        let total = members.len();
        let active = members
            .iter()
            .filter(|index| containers[**index].state.is_active())
            .count();
        members.retain(visible);
        if members.is_empty() {
            continue;
        }
        order(&mut members);
        let expanded = !collapsed.contains(name);
        rows.push(Row::Stack {
            name: name.to_owned(),
            active,
            total,
            expanded,
        });
        if expanded {
            rows.extend(
                members
                    .into_iter()
                    .map(|index| Row::Container { index, depth: 1 }),
            );
        }
    }
    loose.retain(visible);
    order(&mut loose);
    rows.extend(
        loose
            .into_iter()
            .map(|index| Row::Container { index, depth: 0 }),
    );
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ComposeInfo, ContainerState};

    fn container(name: &str, stack: Option<(&str, &str)>, state: ContainerState) -> Container {
        Container {
            id: format!("id-{name}"),
            name: name.into(),
            image: "img".into(),
            state,
            exit_code: None,
            health: None,
            created: None,
            ports: Vec::new(),
            binds: Vec::new(),
            compose: stack.map(|(project, service)| ComposeInfo {
                project: project.into(),
                service: service.into(),
                working_dir: None,
                config_files: Vec::new(),
            }),
        }
    }

    fn sample() -> Vec<Container> {
        vec![
            container("loose-old", None, ContainerState::Exited),
            container("shop-web-1", Some(("shop", "web")), ContainerState::Running),
            container("shop-db-1", Some(("shop", "db")), ContainerState::Exited),
            container("loose", None, ContainerState::Running),
            container("api-app-1", Some(("api", "app")), ContainerState::Exited),
        ]
    }

    #[test]
    fn groups_stacks_first_then_loose_containers() {
        let containers = sample();
        let rows = rows(&containers, &BTreeSet::new(), true);
        let keys: Vec<String> = rows.iter().map(|row| row.key(&containers)).collect();
        assert_eq!(
            keys,
            [
                "stack:api",
                "id-api-app-1",
                "stack:shop",
                "id-shop-web-1",
                "id-shop-db-1",
                "id-loose",
                "id-loose-old",
            ]
        );
        assert_eq!(
            rows[2],
            Row::Stack {
                name: "shop".into(),
                active: 1,
                total: 2,
                expanded: true
            }
        );
    }

    #[test]
    fn hides_stopped_and_empty_stacks() {
        let containers = sample();
        let rows = rows(&containers, &BTreeSet::new(), false);
        let keys: Vec<String> = rows.iter().map(|row| row.key(&containers)).collect();
        assert_eq!(keys, ["stack:shop", "id-shop-web-1", "id-loose"]);
    }

    #[test]
    fn collapsed_stacks_hide_their_services() {
        let containers = sample();
        let collapsed = BTreeSet::from(["shop".to_owned()]);
        let rows = rows(&containers, &collapsed, true);
        let keys: Vec<String> = rows.iter().map(|row| row.key(&containers)).collect();
        assert_eq!(
            keys,
            [
                "stack:api",
                "id-api-app-1",
                "stack:shop",
                "id-loose",
                "id-loose-old"
            ]
        );
    }
}
