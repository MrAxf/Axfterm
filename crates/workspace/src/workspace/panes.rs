//! Paneles: dividir, cerrar, colapsar y redimensionar splits.

use crate::layout::{Branch, SplitAxis};
use crate::pane::Pane;
use crate::{PaneId, TabId, WorkspaceError};

use super::{Focus, Workspace};

/// Ratio inicial de un split nuevo.
const INITIAL_RATIO: f32 = 0.5;

impl Workspace {
    /// Divide `pane` en `axis`; el panel nuevo queda en `side` y recibe el
    /// foco.
    ///
    /// Con `tab`, la pestaña (de cualquier panel) se mueve al panel nuevo sin
    /// recrear su PTY; si su panel origen queda vacío, colapsa. Sin `tab`, el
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
        if let Some(tab) = tab
            && self.pane_of_tab(tab).is_none()
        {
            return Err(WorkspaceError::UnknownTab(tab));
        }
        let new_pane = self.ids.take_pane();
        if !self
            .layout
            .split_with_side(pane, new_pane, axis, side, INITIAL_RATIO)
        {
            return Err(WorkspaceError::UnknownPane(pane));
        }
        self.panes.insert(new_pane, Pane::empty());
        self.focus = Focus {
            pane: new_pane,
            tab: None,
        };
        if let Some(tab) = tab {
            self.move_tab(tab, new_pane, 0)?;
        }
        Ok(new_pane)
    }

    /// Cierra un panel y todas sus pestañas; devuelve las destruidas para que
    /// la app cierre sus PTYs. El último panel se conserva vacío.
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
        if !self.collapse_if_empty(pane) {
            self.focus_on_pane(pane);
        }
        Ok(closed)
    }

    /// Ajusta el ratio del split en `path` (acotado a `MIN_RATIO`). Devuelve
    /// `false` si `path` no apunta a un split.
    pub fn set_split_ratio(&mut self, path: &[Branch], ratio: f32) -> bool {
        self.layout.set_ratio_at(path, ratio)
    }

    /// Colapsa `pane` si está vacío y no es el último panel. Si tenía el foco,
    /// pasa a su hermano. Devuelve `true` si colapsó.
    pub(super) fn collapse_if_empty(&mut self, pane: PaneId) -> bool {
        let empty = self
            .panes
            .get(&pane)
            .is_some_and(|pane| pane.tabs.is_empty());
        if !empty || self.layout.is_leaf() {
            return false;
        }
        let sibling = self.layout.sibling_of(pane);
        if !self.layout.collapse(pane) {
            return false;
        }
        self.panes.remove(&pane);
        if self.focus.pane == pane {
            let next = sibling
                .filter(|next| self.panes.contains_key(next))
                .or_else(|| self.layout.leaves().first().copied());
            if let Some(next) = next {
                self.focus_on_pane(next);
            }
        }
        true
    }
}
