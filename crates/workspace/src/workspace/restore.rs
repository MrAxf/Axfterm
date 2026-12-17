//! Conversión entre el workspace y su sesión, con saneado al restaurar.
//!
//! Restaurar es idempotente y nunca deja referencias a IDs desaparecidos: una
//! sesión manipulada o de una build con errores produce un workspace válido.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use crate::layout::PaneTree;
use crate::pane::Pane;
use crate::project::{Project, ProjectHost, normalize_stored_root};
use crate::session::{SESSION_VERSION, SHARED_LAYOUT_VERSION, WorkspaceSession};
use crate::{PaneId, ProjectId, TabId};

use super::{ProjectLayout, Workspace};

impl Workspace {
    /// Foto serializable del workspace para `session.json`.
    pub fn to_session(&self) -> WorkspaceSession {
        WorkspaceSession {
            version: SESSION_VERSION,
            projects: self.projects.clone(),
            current: self.current,
            layout: self.visible.tree.clone(),
            focus: self.focused(),
            parked: self.parked.clone(),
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
            collapsed: self.collapsed.clone(),
            sidebar_order: self.sidebar_order.clone(),
            dock: self.dock.clone(),
            window: self.window.clone(),
            ids: self.ids.clone(),
        }
    }

    /// Restaura un workspace desde su sesión, saneándolo. Una sesión con los
    /// paneles compartidos (versión 1) se reparte entre sus proyectos.
    pub fn from_session(session: WorkspaceSession) -> Self {
        let shared = session.version == SHARED_LAYOUT_VERSION;
        let mut workspace = Self {
            projects: session.projects,
            current: session.current,
            visible: ProjectLayout {
                tree: session.layout,
                focus: session.focus.pane,
            },
            parked: session.parked,
            tabs: session.tabs.into_iter().collect(),
            panes: session.panes.into_iter().collect(),
            collapsed: session.collapsed,
            sidebar_order: session.sidebar_order,
            dock: session.dock,
            window: session.window,
            ids: session.ids,
        };
        if shared {
            workspace.reconcile_ids();
            workspace.split_shared_layout();
        }
        workspace.repair();
        workspace
    }

    /// Sanea el workspace: proyectos duplicados, árboles, pestañas huérfanas
    /// o en el layout de otro proyecto, foco y contadores.
    pub(super) fn repair(&mut self) {
        self.reconcile_ids();
        self.repair_projects();
        let strays = self.repair_owners();
        self.repair_trees();
        self.repair_panes_and_tabs(strays);

        let projects: Vec<_> = self.projects.iter().map(|project| project.id).collect();
        self.collapsed.retain(|id| projects.contains(id));
        self.repair_sidebar_order();
        self.dock.retain_projects(&projects);
    }

    /// Adelanta los contadores por encima de todo ID cargado.
    fn reconcile_ids(&mut self) {
        let mut panes = self.visible.tree.leaves();
        panes.extend(self.parked.values().flat_map(|layout| layout.tree.leaves()));
        panes.extend(self.panes.keys().copied());
        self.ids.reconcile(
            self.projects.iter().map(|project| project.id),
            panes,
            self.tabs.keys().copied(),
            self.tabs.values().map(|tab| tab.terminal_id),
        );
    }

    /// Reparte un árbol compartido: cada proyecto recibe una copia con solo
    /// sus pestañas, sin los paneles que quedan vacíos. El proyecto enfocado
    /// conserva los IDs de panel; los demás estrenan.
    fn split_shared_layout(&mut self) {
        if !self.visible.tree.repair() {
            // `repair_trees` lo reinicia y las pestañas se recolocan después.
            return;
        }
        let shared = self.visible.clone();
        let source: Vec<(PaneId, Pane)> = shared
            .tree
            .leaves()
            .into_iter()
            .map(|id| (id, self.panes.get(&id).cloned().unwrap_or_default()))
            .collect();
        let owner = |tab: &TabId| self.tabs.get(tab).map(|tab| tab.project_id);
        let focused = source
            .iter()
            .find(|(id, _)| *id == shared.focus)
            .and_then(|(_, pane)| pane.active.as_ref().or(pane.tabs.first()))
            .and_then(owner);
        let current = focused
            .or_else(|| {
                source
                    .iter()
                    .flat_map(|(_, pane)| &pane.tabs)
                    .find_map(owner)
            })
            .or_else(|| self.projects.first().map(|project| project.id));
        let Some(current) = current else {
            return;
        };
        self.current = Some(current);

        let projects: Vec<_> = self.projects.iter().map(|project| project.id).collect();
        for project in projects {
            let mut own = Vec::new();
            let mut layout = shared.clone();
            for (id, pane) in &source {
                let mut kept = pane.clone();
                kept.tabs.retain(|tab| {
                    self.tabs
                        .get(tab)
                        .is_some_and(|tab| tab.project_id == project)
                });
                kept.repair_active();
                // Un panel que ya estaba vacío es del proyecto enfocado.
                let keep = !kept.tabs.is_empty() || (project == current && pane.tabs.is_empty());
                if keep || !layout.tree.collapse(*id) {
                    own.push((*id, kept));
                }
            }
            if project != current && own.iter().all(|(_, pane)| pane.tabs.is_empty()) {
                continue;
            }
            if !layout.tree.contains(layout.focus)
                && let Some((first, _)) = own.first()
            {
                layout.focus = *first;
            }
            if project == current {
                self.panes.extend(own);
                self.visible = layout;
            } else {
                let renamed: HashMap<PaneId, PaneId> = own
                    .iter()
                    .map(|(id, _)| (*id, self.ids.take_pane()))
                    .collect();
                let fresh = |id: PaneId| renamed.get(&id).copied().unwrap_or(id);
                layout.tree.rename_leaves(&fresh);
                layout.focus = fresh(layout.focus);
                self.panes
                    .extend(own.into_iter().map(|(id, pane)| (fresh(id), pane)));
                self.parked.insert(project, layout);
            }
        }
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
        if let Some(owner) = self.current.and_then(|id| replacements.get(&id)) {
            self.current = Some(*owner);
        }
    }

    /// Deja un proyecto actual vivo y un único layout por proyecto vivo.
    /// Devuelve las pestañas de los layouts descartados, por recolocar.
    fn repair_owners(&mut self) -> Vec<TabId> {
        let alive: HashSet<_> = self.projects.iter().map(|project| project.id).collect();
        self.current = self
            .current
            .filter(|id| alive.contains(id))
            .or_else(|| {
                let tab = self.panes.get(&self.visible.focus)?.active?;
                let project = self.tabs.get(&tab)?.project_id;
                alive.contains(&project).then_some(project)
            })
            .or_else(|| self.projects.first().map(|project| project.id));

        let (mut parked, mut discarded): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.parked)
                .into_iter()
                .partition(|(id, _)| alive.contains(id));
        if let Some(current) = self.current
            && let Some(duplicate) = parked.remove(&current)
        {
            discarded.insert(current, duplicate);
        }
        self.parked = parked;
        discarded
            .values()
            .flat_map(|layout| layout.tree.leaves())
            .filter_map(|id| self.panes.get(&id))
            .flat_map(|pane| pane.tabs.iter().copied())
            .collect()
    }

    /// Sanea cada árbol: ratios, hojas únicas también entre proyectos y un
    /// panel enfocado que exista.
    fn repair_trees(&mut self) {
        let mut seen: HashSet<PaneId> = HashSet::new();
        let ids = &mut self.ids;
        for layout in std::iter::once(&mut self.visible).chain(self.parked.values_mut()) {
            let valid = layout.tree.repair();
            let mut leaves = layout.tree.leaves();
            if !valid || leaves.iter().any(|id| seen.contains(id)) {
                // Se conserva la primera hoja libre y se reinicia el árbol.
                let pane = leaves
                    .iter()
                    .copied()
                    .find(|id| !seen.contains(id))
                    .unwrap_or_else(|| ids.take_pane());
                layout.tree = PaneTree::leaf(pane);
                leaves = vec![pane];
            }
            if !leaves.contains(&layout.focus)
                && let Some(first) = leaves.first()
            {
                layout.focus = *first;
            }
            seen.extend(leaves);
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

    /// Cada pestaña queda en un único panel del layout de su proyecto, con
    /// proyecto vivo y terminal única. Las que estaban en el de otro
    /// (`strays` y las que se encuentren) se recolocan; el resto se descarta.
    fn repair_panes_and_tabs(&mut self, mut strays: Vec<TabId>) {
        let alive: HashSet<_> = self.projects.iter().map(|project| project.id).collect();
        let mut owned: Vec<(Option<ProjectId>, PaneId)> = Vec::new();
        for pane in self.visible.tree.leaves() {
            owned.push((self.current, pane));
        }
        for (project, layout) in &self.parked {
            for pane in layout.tree.leaves() {
                owned.push((Some(*project), pane));
            }
        }
        let mut placed: HashSet<TabId> = HashSet::new();
        let mut terminals = HashSet::new();
        let mut emptied = Vec::new();

        for (owner, pane_id) in owned {
            let pane = self.panes.entry(pane_id).or_default();
            let before = strays.len();
            pane.tabs.retain(|tab_id| {
                let Some(tab) = self.tabs.get(tab_id) else {
                    return false;
                };
                if Some(tab.project_id) != owner {
                    strays.push(*tab_id);
                    return false;
                }
                let valid = !placed.contains(tab_id) && !terminals.contains(&tab.terminal_id);
                if valid {
                    placed.insert(*tab_id);
                    terminals.insert(tab.terminal_id);
                }
                valid
            });
            pane.repair_active();
            if pane.tabs.is_empty() && strays.len() > before {
                emptied.push(pane_id);
            }
        }

        for tab_id in strays {
            let Some(tab) = self.tabs.get(&tab_id) else {
                continue;
            };
            let (project, terminal) = (tab.project_id, tab.terminal_id);
            if !alive.contains(&project)
                || placed.contains(&tab_id)
                || terminals.contains(&terminal)
            {
                continue;
            }
            placed.insert(tab_id);
            terminals.insert(terminal);
            let focus = match self.layout_of(project) {
                Some(layout) => layout.focus,
                None => {
                    let layout = self.new_layout();
                    let focus = layout.focus;
                    self.parked.insert(project, layout);
                    focus
                }
            };
            let pane = self.panes.entry(focus).or_default();
            pane.tabs.push(tab_id);
            pane.repair_active();
        }
        for pane in emptied {
            self.collapse_if_empty(pane);
        }

        let mut leaves: HashSet<_> = self.visible.tree.leaves().into_iter().collect();
        leaves.extend(self.parked.values().flat_map(|layout| layout.tree.leaves()));
        self.panes.retain(|id, _| leaves.contains(id));
        self.tabs.retain(|id, _| placed.contains(id));
        for tab in self.tabs.values_mut() {
            if tab.auto_title.is_empty() {
                tab.auto_title = tab.title.clone();
            }
        }
    }
}
