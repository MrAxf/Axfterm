//! Estado persistente del panel derecho: vista abierta y carpetas desplegadas
//! del explorador.

use std::collections::{BTreeMap, BTreeSet};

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

    /// ¿Archivos de Git en árbol?
    pub(crate) fn git_tree_view(&self) -> bool {
        self.workspace.dock().git_tree
    }

    /// Cambia entre lista y árbol en Git.
    pub(crate) fn set_git_tree_view(&mut self, tree: bool, cx: &mut Context<'_, Self>) {
        if self.workspace.dock().git_tree != tree {
            self.workspace.dock_mut().git_tree = tree;
            self.changed(cx);
        }
    }

    /// Pesos (por mil) de las secciones del panel Git.
    pub(crate) fn git_section_weights(&self) -> &BTreeMap<String, u16> {
        &self.workspace.dock().git_sections
    }

    /// Guarda los pesos de las secciones del panel Git.
    pub(crate) fn set_git_section_weights(
        &mut self,
        weights: BTreeMap<String, u16>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.workspace.dock().git_sections != weights {
            self.workspace.dock_mut().git_sections = weights;
            self.changed(cx);
        }
    }

    /// Secciones plegadas del panel Git.
    pub(crate) fn git_collapsed_sections(&self) -> &BTreeSet<String> {
        &self.workspace.dock().git_collapsed_sections
    }

    /// Pliega o despliega una sección del panel Git.
    pub(crate) fn set_git_section_collapsed(
        &mut self,
        id: &str,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let sections = &mut self.workspace.dock_mut().git_collapsed_sections;
        let changed = if collapsed {
            sections.insert(id.to_owned())
        } else {
            sections.remove(id)
        };
        if changed {
            self.changed(cx);
        }
    }

    /// ¿El grafo de Git muestra todas las ramas?
    pub(crate) fn git_graph_all(&self) -> bool {
        self.workspace.dock().git_graph_all
    }

    /// Cambia el alcance del grafo de Git.
    pub(crate) fn set_git_graph_all(&mut self, all: bool, cx: &mut Context<'_, Self>) {
        if self.workspace.dock().git_graph_all != all {
            self.workspace.dock_mut().git_graph_all = all;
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

    /// Ancho guardado del panel (base de 14 px), si el usuario lo cambió.
    pub(crate) fn dock_width(&self) -> Option<u16> {
        self.workspace.dock().width
    }

    /// Guarda el ancho del panel (base de 14 px); `None` vuelve al
    /// predeterminado.
    pub(crate) fn set_dock_width(&mut self, width: Option<u16>, cx: &mut Context<'_, Self>) {
        if self.workspace.dock().width != width {
            self.workspace.dock_mut().width = width;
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
