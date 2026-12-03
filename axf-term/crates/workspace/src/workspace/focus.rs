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
    /// Foco actual.
    pub fn focused(&self) -> Focus {
        self.focus
    }

    /// Enfoca una pestaña viva y la activa en su panel.
    pub fn focus_tab(&mut self, tab: TabId) -> Result<(), WorkspaceError> {
        let pane = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        let pane_state = self
            .panes
            .get_mut(&pane)
            .ok_or(WorkspaceError::UnknownPane(pane))?;
        pane_state.active = Some(tab);
        self.focus = Focus {
            pane,
            tab: Some(tab),
        };
        Ok(())
    }

    /// Enfoca un panel y su pestaña activa.
    pub fn focus_pane(&mut self, pane: PaneId) -> Result<(), WorkspaceError> {
        if !self.panes.contains_key(&pane) {
            return Err(WorkspaceError::UnknownPane(pane));
        }
        self.focus_on_pane(pane);
        Ok(())
    }

    /// Panel vecino de `pane` en la dirección pedida (geometría del layout).
    pub fn neighbor(&self, pane: PaneId, direction: Direction) -> Option<PaneId> {
        self.layout.neighbor(pane, direction)
    }

    /// Mueve el foco al panel vecino del enfocado. Devuelve el panel nuevo, o
    /// `None` si no hay vecino en esa dirección (el foco no cambia).
    pub fn focus_neighbor(&mut self, direction: Direction) -> Option<PaneId> {
        let next = self.neighbor(self.focus.pane, direction)?;
        self.focus_on_pane(next);
        Some(next)
    }

    /// Enfoca un panel que se sabe vivo.
    pub(super) fn focus_on_pane(&mut self, pane: PaneId) {
        let active = self.panes.get(&pane).and_then(|pane| pane.active);
        self.focus = Focus { pane, tab: active };
    }
}
