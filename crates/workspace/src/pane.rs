//! Paneles: lista ordenada de pestañas y cuál está activa.

use serde::{Deserialize, Serialize};

use crate::TabId;

/// Panel hoja del layout con su tab strip.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pane {
    /// Pestañas en orden de la tab strip.
    pub tabs: Vec<TabId>,
    /// Pestaña activa; `None` en un panel vacío.
    pub active: Option<TabId>,
}

impl Pane {
    /// Panel vacío válido.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Índice de la pestaña activa dentro de `tabs`.
    pub fn active_index(&self) -> Option<usize> {
        let active = self.active?;
        self.tabs.iter().position(|tab| *tab == active)
    }

    /// Repara `active` si apunta a una pestaña que ya no está en el panel.
    pub(crate) fn repair_active(&mut self) {
        if self
            .active
            .is_some_and(|active| !self.tabs.contains(&active))
        {
            self.active = None;
        }
        if self.active.is_none() {
            self.active = self.tabs.first().copied();
        }
    }

    /// Quita una pestaña. Si era la activa, pasa a la vecina derecha y, si no
    /// hay, a la izquierda. Devuelve `false` si no estaba.
    pub(crate) fn remove_tab(&mut self, tab: TabId) -> bool {
        let Some(index) = self.tabs.iter().position(|id| *id == tab) else {
            return false;
        };
        self.tabs.remove(index);
        if self.active == Some(tab) {
            self.active = self
                .tabs
                .get(index)
                .or_else(|| self.tabs.get(index.saturating_sub(1)))
                .copied();
        }
        true
    }

    /// Inserta una pestaña en `index` (acotado) y la activa.
    pub(crate) fn insert_tab(&mut self, index: usize, tab: TabId) {
        let index = index.min(self.tabs.len());
        self.tabs.insert(index, tab);
        self.active = Some(tab);
    }

    /// Añade una pestaña al final sin quitar la activa; si el panel estaba
    /// vacío, es la activa.
    pub(crate) fn push_tab_background(&mut self, tab: TabId) {
        self.tabs.push(tab);
        self.active.get_or_insert(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(value: u64) -> TabId {
        TabId::new(value)
    }

    #[test]
    fn removing_the_active_tab_activates_right_then_left() {
        let mut pane = Pane::empty();
        for id in 1..=3 {
            pane.insert_tab(usize::MAX, tab(id));
        }
        pane.active = Some(tab(2));
        assert!(pane.remove_tab(tab(2)));
        assert_eq!(pane.active, Some(tab(3)));
        assert!(pane.remove_tab(tab(3)));
        assert_eq!(pane.active, Some(tab(1)));
        assert!(!pane.remove_tab(tab(3)));
    }

    #[test]
    fn repair_points_active_to_a_live_tab() {
        let mut pane = Pane {
            tabs: vec![tab(1), tab(2)],
            active: Some(tab(9)),
        };
        pane.repair_active();
        assert_eq!(pane.active, Some(tab(1)));
        assert_eq!(pane.active_index(), Some(0));
    }
}
