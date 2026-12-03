//! Estado persistente del panel derecho (dock): qué vista está abierta y qué
//! carpetas del explorador están desplegadas en cada proyecto.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ProjectId;

/// Máximo de carpetas desplegadas que se recuerdan por proyecto.
pub const MAX_EXPANDED_DIRS: usize = 512;

/// Estado del dock derecho.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockState {
    /// Sección activa (`"explorer"`); `None` usa la predeterminada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    /// Dock entero oculto (activity bar incluida), como la sidebar izquierda.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Carpetas desplegadas del explorador por proyecto (rutas relativas con
    /// `/`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expanded: BTreeMap<ProjectId, BTreeSet<String>>,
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

    /// Olvida los proyectos que ya no existen.
    pub fn retain_projects(&mut self, projects: &[ProjectId]) {
        self.expanded.retain(|id, _| projects.contains(id));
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
            ..DockState::default()
        };
        dock.set_expanded_dirs(ProjectId::new(7), ["a/b".to_owned()].into());
        let text = serde_json::to_string(&dock).expect("serializa");
        let back: DockState = serde_json::from_str(&text).expect("deserializa");
        assert_eq!(back, dock);
        dock.retain_projects(&[]);
        assert!(dock.expanded.is_empty());
    }
}
