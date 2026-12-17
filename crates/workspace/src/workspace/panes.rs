//! Paneles: dividir, cerrar, colapsar y redimensionar splits.

use crate::layout::{Branch, SplitAxis};
use crate::pane::Pane;
use crate::{PaneId, TabId, WorkspaceError};

use super::Workspace;

/// Ratio inicial de un split nuevo.
const INITIAL_RATIO: f32 = 0.5;

impl Workspace {
    /// Divide `pane` en `axis`; el panel nuevo queda en `side` y recibe el
    /// foco.
    ///
    /// Con `tab`, la pestaña (de cualquier panel del mismo proyecto) se mueve
    /// al panel nuevo sin recrear su PTY; si su panel origen queda vacío, colapsa. Sin `tab`, el
    /// panel nuevo nace vacío.
    pub fn split_pane(
        &mut self,
        pane: PaneId,
        axis: SplitAxis,
        side: Branch,
        tab: Option<TabId>,
    ) -> Result<PaneId, WorkspaceError> {
        if !self.panes.contains_key(&pane) {
            return Err(WorkspaceError::UnknownPane(pane));
        }
        if let Some(tab) = tab {
            self.check_same_project(tab, pane)?;
        }
        self.focus_pane(pane)?;
        let new_pane = self.ids.take_pane();
        if !self
            .visible
            .tree
            .split_with_side(pane, new_pane, axis, side, INITIAL_RATIO)
        {
            return Err(WorkspaceError::UnknownPane(pane));
        }
        self.panes.insert(new_pane, Pane::empty());
        self.visible.focus = new_pane;
        if let Some(tab) = tab {
            self.move_tab(tab, new_pane, 0)?;
        }
        Ok(new_pane)
    }

    /// Cierra un panel y todas sus pestañas; devuelve las destruidas para que
    /// la app cierre sus PTYs. El último panel del proyecto se conserva vacío.
    pub fn close_pane(&mut self, pane: PaneId) -> Result<Vec<TabId>, WorkspaceError> {
        let state = self
            .panes
            .get_mut(&pane)
            .ok_or(WorkspaceError::UnknownPane(pane))?;
        let closed = std::mem::take(&mut state.tabs);
        state.active = None;
        for tab in &closed {
            self.tabs.remove(tab);
        }
        self.sidebar_order.retain(|id| !closed.contains(id));
        self.collapse_if_empty(pane);
        Ok(closed)
    }

    /// Ajusta el ratio del split en `path` (acotado a `MIN_RATIO`). Devuelve
    /// `false` si `path` no apunta a un split.
    pub fn set_split_ratio(&mut self, path: &[Branch], ratio: f32) -> bool {
        self.visible.tree.set_ratio_at(path, ratio)
    }

    /// Colapsa `pane` si está vacío y no es el último de su proyecto. Si
    /// tenía el foco, pasa a su hermano. Devuelve `true` si colapsó.
    pub(super) fn collapse_if_empty(&mut self, pane: PaneId) -> bool {
        let empty = self
            .panes
            .get(&pane)
            .is_some_and(|pane| pane.tabs.is_empty());
        if !empty {
            return false;
        }
        let Some(layout) = self.layout_with_pane_mut(pane) else {
            return false;
        };
        let sibling = layout.tree.sibling_of(pane);
        if !layout.tree.collapse(pane) {
            return false;
        }
        if layout.focus == pane
            && let Some(next) = sibling.or_else(|| layout.tree.leaves().first().copied())
        {
            layout.focus = next;
        }
        self.panes.remove(&pane);
        true
    }

    /// Comprueba que la pestaña y el panel existen y son del mismo proyecto.
    pub(super) fn check_same_project(
        &self,
        tab: TabId,
        pane: PaneId,
    ) -> Result<(), WorkspaceError> {
        let owner = self
            .tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?
            .project_id;
        let project = self
            .project_of_pane(pane)
            .ok_or(WorkspaceError::UnknownPane(pane))?;
        if owner != project {
            return Err(WorkspaceError::CrossProjectMove { tab, project });
        }
        Ok(())
    }
}
