//! Estado persistente del panel derecho: vista abierta y carpetas desplegadas
//! del explorador.

use std::collections::BTreeSet;

use axf_ui::gpui::Context;
use axf_workspace::ProjectId;

use super::AppModel;
use crate::right_dock::{DockPanel, normalize_order};

impl AppModel {
    /// Sección activa del panel derecho (el explorador si no hay ninguna).
    pub(crate) fn dock_panel(&self) -> DockPanel {
        self.workspace
            .dock()
            .panel
            .as_deref()
            .and_then(DockPanel::from_id)
            .unwrap_or(DockPanel::Explorer)
    }

    /// Cambia la sección activa del panel derecho.
    pub(crate) fn set_dock_panel(&mut self, panel: DockPanel, cx: &mut Context<'_, Self>) {
        let id = Some(panel.id().to_owned());
        if self.workspace.dock().panel != id {
            self.workspace.dock_mut().panel = id;
            self.changed(cx);
        }
    }

    /// Orden de las secciones en el raíl.
    pub(crate) fn dock_order(&self) -> Vec<DockPanel> {
        normalize_order(&self.workspace.dock().order)
    }

    /// Guarda el orden de las secciones del raíl.
    pub(crate) fn set_dock_order(&mut self, order: &[DockPanel], cx: &mut Context<'_, Self>) {
        let ids: Vec<String> = order.iter().map(|panel| panel.id().to_owned()).collect();
        if self.workspace.dock().order != ids {
            self.workspace.dock_mut().order = ids;
            self.changed(cx);
        }
    }

    /// ¿Está abierto el panel derecho?
    pub(crate) fn dock_visible(&self) -> bool {
        !self.workspace.dock().hidden
    }

    /// Muestra u oculta el dock entero.
    pub(crate) fn set_dock_visible(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        if self.workspace.dock().hidden == visible {
            self.workspace.dock_mut().hidden = !visible;
            self.changed(cx);
        }
    }

    /// Recuerda las carpetas desplegadas del explorador en un proyecto.
    pub(crate) fn set_explorer_expanded(
        &mut self,
        project: ProjectId,
        dirs: BTreeSet<String>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.workspace.dock_mut().set_expanded_dirs(project, dirs) {
            self.changed(cx);
        }
    }
}
