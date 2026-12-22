//! Estado persistente del panel derecho (dock): qué vista está abierta y qué
//! carpetas del explorador están desplegadas en cada proyecto; a qué proyecto
//! pertenece cada contenedor y qué stacks de Compose están plegados.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ProjectId;

/// Máximo de carpetas desplegadas que se recuerdan por proyecto.
pub const MAX_EXPANDED_DIRS: usize = 512;
/// Máximo de contenedores con proyecto asignado que se recuerdan.
pub const MAX_CONTAINER_OWNERS: usize = 1024;

/// Estado del dock derecho.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockState {
    /// Sección activa (`"explorer"`); `None` usa la predeterminada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    /// Dock entero oculto (activity bar incluida), como la sidebar izquierda.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Ancho del panel en la base histórica de 14 px (se escala con la
    /// fuente); `None` usa el predeterminado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    /// Orden de las secciones en el raíl (ids); vacío usa el predeterminado.
    /// Los ids desconocidos se ignoran y los que falten van al final.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Archivos de la sección Git en árbol (si no, en lista).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_tree: bool,
    /// Peso (por mil) de cada sección del panel Git por id (`"changes"`,
    /// `"graph"`); las que falten usan el predeterminado.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub git_sections: BTreeMap<String, u16>,
    /// Secciones plegadas del panel Git (ids).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub git_collapsed_sections: BTreeSet<String>,
    /// El grafo de Git muestra todas las ramas (si no, la actual y su
    /// upstream).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_graph_all: bool,
    /// Carpetas desplegadas del explorador por proyecto (rutas relativas con
    /// `/`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expanded: BTreeMap<ProjectId, BTreeSet<String>>,
    /// Proyecto de cada contenedor (id completo) que no se deduce de sus
    /// labels: el CLI se vio colgando de una pestaña del proyecto o el
    /// usuario lo asignó a mano.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub container_owners: BTreeMap<String, ProjectId>,
    /// Stacks de Compose plegados en la sección de contenedores.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_stacks: BTreeSet<String>,
}

impl DockState {
    /// Carpetas desplegadas de un proyecto.
    pub fn expanded_dirs(&self, project: ProjectId) -> Option<&BTreeSet<String>> {
        self.expanded.get(&project)
    }

    /// Sustituye las carpetas desplegadas de un proyecto (acotadas). Devuelve
    /// `true` si cambió algo.
    pub fn set_expanded_dirs(&mut self, project: ProjectId, dirs: BTreeSet<String>) -> bool {
        let dirs: BTreeSet<String> = dirs.into_iter().take(MAX_EXPANDED_DIRS).collect();
        if self
            .expanded
            .get(&project)
            .map_or(dirs.is_empty(), |old| *old == dirs)
        {
            return false;
        }
        if dirs.is_empty() {
            self.expanded.remove(&project);
        } else {
            self.expanded.insert(project, dirs);
        }
        true
    }

    /// Asigna un contenedor a un proyecto. Devuelve `true` si cambió algo.
    pub fn set_container_owner(&mut self, container: &str, project: ProjectId) -> bool {
        if self.container_owners.get(container) == Some(&project) {
            return false;
        }
        if self.container_owners.len() >= MAX_CONTAINER_OWNERS
            && !self.container_owners.contains_key(container)
        {
            return false;
        }
        self.container_owners.insert(container.to_owned(), project);
        true
    }

    /// Conserva las asignaciones para las que `keep` devuelve `true`.
    /// Devuelve `true` si cambió algo.
    pub fn retain_containers(&mut self, keep: impl Fn(&str, ProjectId) -> bool) -> bool {
        let before = self.container_owners.len();
        self.container_owners
            .retain(|id, project| keep(id, *project));
        before != self.container_owners.len()
    }

    /// Olvida los proyectos que ya no existen.
    pub fn retain_projects(&mut self, projects: &[ProjectId]) {
        self.expanded.retain(|id, _| projects.contains(id));
        self.container_owners
            .retain(|_, project| projects.contains(project));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_dirs_report_changes_and_drop_empty_sets() {
        let mut dock = DockState::default();
        let project = ProjectId::new(1);
        let dirs: BTreeSet<String> = ["src".to_owned()].into();
        assert!(dock.set_expanded_dirs(project, dirs.clone()));
        assert!(!dock.set_expanded_dirs(project, dirs));
        assert!(dock.set_expanded_dirs(project, BTreeSet::new()));
        assert!(dock.expanded.is_empty());
        assert!(!dock.set_expanded_dirs(project, BTreeSet::new()));
    }

    #[test]
    fn round_trips_through_json_with_numeric_keys() {
        let mut dock = DockState {
            panel: Some("explorer".into()),
            hidden: true,
            order: vec!["git".into(), "explorer".into()],
            ..DockState::default()
        };
        dock.set_expanded_dirs(ProjectId::new(7), ["a/b".to_owned()].into());
        let text = serde_json::to_string(&dock).expect("serializa");
        let back: DockState = serde_json::from_str(&text).expect("deserializa");
        assert_eq!(back, dock);
        dock.retain_projects(&[]);
        assert!(dock.expanded.is_empty());
    }

    #[test]
    fn old_sessions_without_order_still_load() {
        let back: DockState = serde_json::from_str(r#"{"panel":"git"}"#).expect("deserializa");
        assert!(back.order.is_empty());
    }

    #[test]
    fn container_owners_are_pruned_with_containers_and_projects() {
        let mut dock = DockState::default();
        let (a, b) = (ProjectId::new(1), ProjectId::new(2));
        assert!(dock.set_container_owner("c1", a));
        assert!(!dock.set_container_owner("c1", a));
        assert!(dock.set_container_owner("c2", b));
        assert!(dock.retain_containers(|id, _| id != "c2"));
        assert!(!dock.retain_containers(|_, _| true));
        assert_eq!(dock.container_owners.len(), 1);
        let text = serde_json::to_string(&dock).expect("serializa");
        let back: DockState = serde_json::from_str(&text).expect("deserializa");
        assert_eq!(back, dock);
        dock.retain_projects(&[b]);
        assert!(dock.container_owners.is_empty());
    }
}
