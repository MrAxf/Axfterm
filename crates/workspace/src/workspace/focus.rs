//! Foco del workspace: panel enfocado y su pestaña activa.

use serde::{Deserialize, Serialize};

use crate::layout::Direction;
use crate::{PaneId, TabId, WorkspaceError};

use super::Workspace;

/// Panel enfocado y, si tiene, su pestaña activa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    /// Panel enfocado.
    pub pane: PaneId,
    /// Pestaña enfocada (siempre la activa del panel).
    pub tab: Option<TabId>,
}

impl Workspace {
    /// Foco actual, siempre en el proyecto visible.
    pub fn focused(&self) -> Focus {
        let pane = self.visible.focus;
        Focus {
            pane,
            tab: self.panes.get(&pane).and_then(|pane| pane.active),
        }
    }

    /// Enfoca una pestaña viva y la activa en su panel. Si es de otro
    /// proyecto, lo selecciona.
    pub fn focus_tab(&mut self, tab: TabId) -> Result<(), WorkspaceError> {
        let pane = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        self.focus_pane(pane)?;
        if let Some(state) = self.panes.get_mut(&pane) {
            state.active = Some(tab);
        }
        Ok(())
    }

    /// Enfoca un panel y su pestaña activa. Si es de otro proyecto, lo
    /// selecciona.
    pub fn focus_pane(&mut self, pane: PaneId) -> Result<(), WorkspaceError> {
        if !self.panes.contains_key(&pane) {
            return Err(WorkspaceError::UnknownPane(pane));
        }
        if let Some(project) = self.project_of_pane(pane) {
            self.select_project(project)?;
        }
        self.visible.focus = pane;
        Ok(())
    }

    /// Panel vecino de `pane` en la dirección pedida (geometría del layout).
    pub fn neighbor(&self, pane: PaneId, direction: Direction) -> Option<PaneId> {
        self.visible.tree.neighbor(pane, direction)
    }

    /// Mueve el foco al panel vecino del enfocado. Devuelve el panel nuevo, o
    /// `None` si no hay vecino en esa dirección (el foco no cambia).
    pub fn focus_neighbor(&mut self, direction: Direction) -> Option<PaneId> {
        let next = self.neighbor(self.visible.focus, direction)?;
        self.visible.focus = next;
        Some(next)
    }
}
