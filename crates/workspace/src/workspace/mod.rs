//! Agregado `Workspace`: proyectos, su layout de paneles, pestañas y foco.
//!
//! Todas las operaciones conservan los invariantes del modelo: una pestaña
//! pertenece a un único panel del layout de su proyecto, cada layout tiene al
//! menos un panel y enfoca uno vivo con su pestaña activa. Solo se ve el
//! layout del proyecto actual; el resto espera con sus pestañas intactas.
//!
//! Las operaciones se reparten por responsabilidad: [`projects`], [`tabs`],
//! [`panes`], [`focus`] y [`project_layout`]; [`restore`] convierte desde y hacia la sesión.

mod focus;
mod panes;
mod project_layout;
mod projects;
mod restore;
mod tabs;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ids::IdCounters;
use crate::layout::PaneTree;
use crate::pane::Pane;
use crate::project::Project;
use crate::tab::Tab;
use crate::{DockState, PaneId, ProjectId, TabId, TerminalId, WindowState};

pub use focus::Focus;
pub use project_layout::ProjectLayout;
pub use tabs::NewTab;

/// Modelo puro del workspace de una ventana.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    /// Proyectos en orden de sidebar.
    projects: Vec<Project>,
    /// Proyecto cuyos paneles se ven; `None` solo si no hay proyectos.
    current: Option<ProjectId>,
    /// Layout del proyecto actual (un panel en blanco si no hay ninguno).
    visible: ProjectLayout,
    /// Layouts ocultos de los demás proyectos. Faltan los que nunca se han
    /// visto ni tienen pestañas.
    parked: BTreeMap<ProjectId, ProjectLayout>,
    /// Pestañas por ID.
    tabs: HashMap<TabId, Tab>,
    /// Paneles hoja de todos los layouts, por ID.
    panes: HashMap<PaneId, Pane>,
    /// Proyectos plegados en la sidebar (por defecto, todos desplegados).
    collapsed: BTreeSet<ProjectId>,
    /// Orden de las terminales en la sidebar, propio e independiente del de
    /// los paneles. Las que falten se añaden al final en orden de layout.
    sidebar_order: Vec<TabId>,
    /// Panel derecho (vista abierta y carpetas desplegadas).
    dock: DockState,
    /// Ventana al cerrarse la última vez.
    window: Option<WindowState>,
    /// Contadores de IDs, persistidos para no reutilizarlos.
    ids: IdCounters,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    /// Workspace vacío: un único panel sin pestañas y ningún proyecto.
    ///
    /// Es un estado válido: la UI muestra el onboarding «Abrir carpeta».
    pub fn new() -> Self {
        let mut ids = IdCounters::new();
        let pane = ids.take_pane();
        Self {
            projects: Vec::new(),
            current: None,
            visible: ProjectLayout::single(pane),
            parked: BTreeMap::new(),
            tabs: HashMap::new(),
            panes: HashMap::from([(pane, Pane::empty())]),
            collapsed: BTreeSet::new(),
            sidebar_order: Vec::new(),
            dock: DockState::default(),
            window: None,
            ids,
        }
    }

    /// Sinónimo de [`Self::new`] que hace explícito el estado vacío.
    pub fn empty() -> Self {
        Self::new()
    }

    /// Estado del panel derecho.
    pub fn dock(&self) -> &DockState {
        &self.dock
    }

    /// Estado del panel derecho, editable.
    pub fn dock_mut(&mut self) -> &mut DockState {
        &mut self.dock
    }

    /// Ventana al cerrarse la última vez.
    pub fn window(&self) -> Option<&WindowState> {
        self.window.as_ref()
    }

    /// Recuerda el estado de la ventana para la próxima apertura.
    pub fn set_window(&mut self, window: Option<WindowState>) {
        self.window = window;
    }

    /// Proyectos en orden de sidebar.
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    /// Busca un proyecto por ID.
    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }

    /// Árbol de paneles del proyecto actual.
    pub fn layout(&self) -> &PaneTree {
        &self.visible.tree
    }

    /// Panel por ID, visible u oculto.
    pub fn pane(&self, id: PaneId) -> Option<&Pane> {
        self.panes.get(&id)
    }

    /// Paneles visibles en orden de lectura del layout.
    pub fn panes(&self) -> impl Iterator<Item = (PaneId, &Pane)> + '_ {
        self.visible
            .tree
            .leaves()
            .into_iter()
            .filter_map(|id| self.panes.get(&id).map(|pane| (id, pane)))
    }

    /// Pestaña por ID.
    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.get(&id)
    }

    /// Todas las pestañas, sin orden definido.
    pub fn tabs(&self) -> impl Iterator<Item = (TabId, &Tab)> + '_ {
        self.tabs.iter().map(|(id, tab)| (*id, tab))
    }

    /// Número de pestañas (y terminales) del workspace.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Pestaña que usa una terminal concreta.
    pub fn tab_for_terminal(&self, terminal: TerminalId) -> Option<TabId> {
        self.tabs
            .iter()
            .find(|(_, tab)| tab.terminal_id == terminal)
            .map(|(id, _)| *id)
    }

    /// Panel que contiene una pestaña.
    pub fn pane_of_tab(&self, tab: TabId) -> Option<PaneId> {
        self.panes
            .iter()
            .find(|(_, pane)| pane.tabs.contains(&tab))
            .map(|(id, _)| *id)
    }

    /// Pestañas de un proyecto en orden de layout y de tab strip.
    pub fn tabs_of_project(&self, project: ProjectId) -> Vec<TabId> {
        self.layout_of(project)
            .map(|layout| layout.tree.leaves())
            .unwrap_or_default()
            .iter()
            .filter_map(|pane| self.panes.get(pane))
            .flat_map(|pane| pane.tabs.iter().copied())
            .collect()
    }

    /// Pestañas de un proyecto en orden de sidebar: primero las ordenadas
    /// explícitamente y después, en orden de layout, las que falten.
    pub fn sidebar_tabs_of_project(&self, project: ProjectId) -> Vec<TabId> {
        let mut ordered: Vec<TabId> = self
            .sidebar_order
            .iter()
            .copied()
            .filter(|tab| {
                self.tabs
                    .get(tab)
                    .is_some_and(|tab| tab.project_id == project)
            })
            .collect();
        for tab in self.tabs_of_project(project) {
            if !ordered.contains(&tab) {
                ordered.push(tab);
            }
        }
        ordered
    }

    /// `true` si el proyecto tiene alguna pestaña en el layout.
    pub fn project_has_tabs(&self, project: ProjectId) -> bool {
        self.tabs.values().any(|tab| tab.project_id == project)
    }

    /// Contadores de IDs actuales.
    pub fn counters(&self) -> &IdCounters {
        &self.ids
    }
}
