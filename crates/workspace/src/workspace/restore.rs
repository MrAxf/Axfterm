//! Conversión entre el workspace y su sesión, con saneado al restaurar.
//!
//! Restaurar es idempotente y nunca deja referencias a IDs desaparecidos: una
//! sesión manipulada o de una build con errores produce un workspace válido.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::layout::PaneTree;
use crate::pane::Pane;
use crate::project::{Project, ProjectHost, normalize_stored_root};
use crate::session::{SESSION_VERSION, WorkspaceSession};
use crate::{ProjectId, TabId};

use super::{Focus, Workspace};

impl Workspace {
    /// Foto serializable del workspace para `session.json`.
    pub fn to_session(&self) -> WorkspaceSession {
        WorkspaceSession {
            version: SESSION_VERSION,
            projects: self.projects.clone(),
            layout: self.layout.clone(),
            panes: self
                .panes
                .iter()
                .map(|(id, pane)| (*id, pane.clone()))
                .collect(),
            tabs: self
                .tabs
                .iter()
                .map(|(id, tab)| (*id, tab.clone()))
                .collect(),
            focus: self.focus,
            collapsed: self.collapsed.clone(),
            sidebar_order: self.sidebar_order.clone(),
            dock: self.dock.clone(),
            window: self.window.clone(),
            ids: self.ids.clone(),
        }
    }

    /// Restaura un workspace desde su sesión, saneándolo.
    pub fn from_session(session: WorkspaceSession) -> Self {
        let mut workspace = Self {
            projects: session.projects,
            layout: session.layout,
            tabs: session.tabs.into_iter().collect(),
            panes: session.panes.into_iter().collect(),
            focus: session.focus,
            collapsed: session.collapsed,
            sidebar_order: session.sidebar_order,
            dock: session.dock,
            window: session.window,
            ids: session.ids,
        };
        workspace.repair();
        workspace
    }

    /// Sanea el workspace: proyectos duplicados, árbol, pestañas huérfanas,
    /// foco y contadores.
    pub(super) fn repair(&mut self) {
        self.repair_projects();
        self.repair_layout();
        self.repair_panes_and_tabs();
        self.repair_focus();

        let projects: Vec<_> = self.projects.iter().map(|project| project.id).collect();
        let panes = self.layout.leaves();
        let tabs: Vec<_> = self.tabs.keys().copied().collect();
        let terminals: Vec<_> = self.tabs.values().map(|tab| tab.terminal_id).collect();
        self.ids
            .reconcile(projects.iter().copied(), panes, tabs, terminals);
        self.collapsed.retain(|id| projects.contains(id));
        self.repair_sidebar_order();
        self.dock.retain_projects(&projects);
    }

    /// Normaliza roots y fusiona proyectos con el mismo `(host, root)`; sus
    /// pestañas pasan al primero.
    fn repair_projects(&mut self) {
        let mut seen_ids = HashSet::new();
        let mut owners: HashMap<(ProjectHost, PathBuf), ProjectId> = HashMap::new();
        let mut replacements: HashMap<ProjectId, ProjectId> = HashMap::new();
        let mut kept: Vec<Project> = Vec::with_capacity(self.projects.len());

        for mut project in self.projects.drain(..) {
            project.root = normalize_stored_root(&project.root, &project.host);
            if !seen_ids.insert(project.id) {
                continue;
            }
            let key = (project.host.clone(), project.root.clone());
            if let Some(owner) = owners.get(&key) {
                replacements.insert(project.id, *owner);
                continue;
            }
            owners.insert(key, project.id);
            kept.push(project);
        }
        self.projects = kept;
        for tab in self.tabs.values_mut() {
            if let Some(owner) = replacements.get(&tab.project_id) {
                tab.project_id = *owner;
            }
        }
    }

    /// Quita del orden de la sidebar las pestañas inexistentes y duplicadas.
    /// Las que falten se añaden al pintar (ver `sidebar_tabs_of_project`).
    fn repair_sidebar_order(&mut self) {
        let mut seen = HashSet::new();
        let tabs = &self.tabs;
        self.sidebar_order
            .retain(|id| tabs.contains_key(id) && seen.insert(*id));
    }

    fn repair_layout(&mut self) {
        if !self.layout.repair() {
            // Hojas duplicadas: se conserva la primera y se reinicia el árbol.
            let pane = match self.layout.leaves().first() {
                Some(pane) => *pane,
                None => self.ids.take_pane(),
            };
            self.layout = PaneTree::leaf(pane);
        }
    }

    /// Cada pestaña queda en un único panel hoja, con proyecto vivo y
    /// terminal única; el resto se descarta.
    fn repair_panes_and_tabs(&mut self) {
        let leaves = self.layout.leaves();
        let projects: HashSet<_> = self.projects.iter().map(|project| project.id).collect();
        let mut placed: HashSet<TabId> = HashSet::new();
        let mut terminals = HashSet::new();

        for pane_id in &leaves {
            let pane = self.panes.entry(*pane_id).or_default();
            pane.tabs.retain(|tab_id| {
                let Some(tab) = self.tabs.get(tab_id) else {
                    return false;
                };
                let valid = projects.contains(&tab.project_id)
                    && !placed.contains(tab_id)
                    && !terminals.contains(&tab.terminal_id);
                if valid {
                    placed.insert(*tab_id);
                    terminals.insert(tab.terminal_id);
                }
                valid
            });
            pane.repair_active();
        }

        let leaves: HashSet<_> = leaves.into_iter().collect();
        self.panes.retain(|id, _| leaves.contains(id));
        self.tabs.retain(|id, _| placed.contains(id));
        for tab in self.tabs.values_mut() {
            if tab.auto_title.is_empty() {
                tab.auto_title = tab.title.clone();
            }
        }
    }

    fn repair_focus(&mut self) {
        let leaves = self.layout.leaves();
        let Some(first) = leaves.first().copied() else {
            // Imposible con un `PaneTree` bien formado; deja un estado usable.
            let pane = self.ids.take_pane();
            self.layout = PaneTree::leaf(pane);
            self.panes.insert(pane, Pane::empty());
            self.focus = Focus { pane, tab: None };
            return;
        };
        let pane = if leaves.contains(&self.focus.pane) {
            self.focus.pane
        } else {
            first
        };
        self.focus_on_pane(pane);
    }
}
