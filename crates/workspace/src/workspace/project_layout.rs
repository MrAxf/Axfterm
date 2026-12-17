//! Layouts por proyecto: cuál se ve, cuáles esperan ocultos y cómo cambiar
//! de uno a otro.
//!
//! Cada proyecto tiene su árbol de paneles. Solo se ve el del proyecto
//! actual; los demás quedan aparcados con sus pestañas intactas. El layout de
//! un proyecto se crea la primera vez que se selecciona o recibe una pestaña.

use serde::{Deserialize, Serialize};

use crate::layout::PaneTree;
use crate::pane::Pane;
use crate::{PaneId, ProjectId, WorkspaceError};

use super::Workspace;

/// Árbol de paneles de un proyecto y su panel enfocado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectLayout {
    /// Árbol de paneles.
    pub tree: PaneTree,
    /// Panel enfocado; la pestaña enfocada es siempre su activa.
    pub focus: PaneId,
}

impl ProjectLayout {
    /// Layout de un único panel.
    pub(super) fn single(pane: PaneId) -> Self {
        Self {
            tree: PaneTree::leaf(pane),
            focus: pane,
        }
    }
}

impl Workspace {
    /// Proyecto actual: el que muestra sus paneles. `None` solo si no hay
    /// proyectos.
    pub fn current_project(&self) -> Option<ProjectId> {
        self.current
    }

    /// Muestra los paneles de un proyecto y aparca los del actual, que
    /// conservan árbol, foco y pestañas.
    pub fn select_project(&mut self, project: ProjectId) -> Result<(), WorkspaceError> {
        if self.project(project).is_none() {
            return Err(WorkspaceError::UnknownProject(project));
        }
        if self.current == Some(project) {
            return Ok(());
        }
        let next = match self.parked.remove(&project) {
            Some(layout) => layout,
            None => self.new_layout(),
        };
        let previous = std::mem::replace(&mut self.visible, next);
        if let Some(current) = self.current.replace(project) {
            self.parked.insert(current, previous);
        }
        Ok(())
    }

    /// Proyecto a `delta` posiciones del actual en la sidebar, dando la
    /// vuelta. `None` si no hay otro.
    pub fn neighbor_project(&self, delta: isize) -> Option<ProjectId> {
        let index = self
            .projects
            .iter()
            .position(|project| Some(project.id) == self.current)?;
        let len = self.projects.len() as isize;
        let next = (index as isize + delta).rem_euclid(len) as usize;
        self.projects
            .get(next)
            .map(|project| project.id)
            .filter(|id| Some(*id) != self.current)
    }

    /// Layout de un proyecto, visible u oculto. `None` si aún no tiene.
    pub(super) fn layout_of(&self, project: ProjectId) -> Option<&ProjectLayout> {
        if self.current == Some(project) {
            Some(&self.visible)
        } else {
            self.parked.get(&project)
        }
    }

    /// Proyecto en cuyo layout está el panel.
    pub(super) fn project_of_pane(&self, pane: PaneId) -> Option<ProjectId> {
        if self.visible.tree.contains(pane) {
            return self.current;
        }
        self.parked
            .iter()
            .find(|(_, layout)| layout.tree.contains(pane))
            .map(|(project, _)| *project)
    }

    /// Layout que contiene el panel, editable.
    pub(super) fn layout_with_pane_mut(&mut self, pane: PaneId) -> Option<&mut ProjectLayout> {
        if self.visible.tree.contains(pane) {
            return Some(&mut self.visible);
        }
        self.parked
            .values_mut()
            .find(|layout| layout.tree.contains(pane))
    }

    /// Olvida el layout de un proyecto ya sin pestañas y, si era el actual,
    /// muestra `next` (o un panel en blanco si no queda ninguno).
    pub(super) fn discard_layout(
        &mut self,
        project: ProjectId,
        next: Option<ProjectId>,
    ) -> Result<(), WorkspaceError> {
        if self.current == Some(project) {
            match next {
                Some(next) => self.select_project(next)?,
                None => {
                    let blank = self.new_layout();
                    let previous = std::mem::replace(&mut self.visible, blank);
                    self.current = None;
                    self.parked.insert(project, previous);
                }
            }
        }
        if let Some(layout) = self.parked.remove(&project) {
            for pane in layout.tree.leaves() {
                self.panes.remove(&pane);
            }
        }
        Ok(())
    }

    /// Crea un panel vacío y un layout con él.
    pub(super) fn new_layout(&mut self) -> ProjectLayout {
        let pane = self.ids.take_pane();
        self.panes.insert(pane, Pane::empty());
        ProjectLayout::single(pane)
    }
}
