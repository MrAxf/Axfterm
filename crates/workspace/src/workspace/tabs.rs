//! Pestañas: abrir, duplicar, cerrar, mover y actualizar título, perfil y
//! directorio.

use axf_config::ProfileId;

use crate::tab::{AgentResume, Tab, TabResume};
use crate::{PaneId, ProjectId, TabId, TerminalId, WorkspaceError};

use super::Workspace;

/// Resultado de crear una pestaña: la app arranca el PTY de `terminal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewTab {
    /// Pestaña creada.
    pub tab: TabId,
    /// Terminal asociada (nueva, sin PTY todavía).
    pub terminal: TerminalId,
    /// Panel que la contiene.
    pub pane: PaneId,
}

impl Workspace {
    /// Abre una pestaña del proyecto al final de `pane` (o de su panel
    /// enfocado), selecciona el proyecto y le da el foco. `pane` debe ser de
    /// ese proyecto. `title` es el título inicial, normalmente el
    /// nombre del perfil. Despliega el proyecto en la sidebar.
    pub fn open_tab(
        &mut self,
        project: ProjectId,
        profile: ProfileId,
        title: impl Into<String>,
        pane: Option<PaneId>,
    ) -> Result<NewTab, WorkspaceError> {
        if self.project(project).is_none() {
            return Err(WorkspaceError::UnknownProject(project));
        }
        if let Some(pane) = pane {
            if !self.panes.contains_key(&pane) {
                return Err(WorkspaceError::UnknownPane(pane));
            }
            if self.project_of_pane(pane) != Some(project) {
                return Err(WorkspaceError::ForeignPane { pane, project });
            }
        }
        self.select_project(project)?;
        let pane = pane.unwrap_or(self.visible.focus);
        let tab = self.ids.take_tab();
        let terminal = self.ids.take_terminal();
        self.tabs
            .insert(tab, Tab::new(project, terminal, profile, title));
        self.place_tab(tab, pane, usize::MAX)?;
        self.sidebar_order.push(tab);
        self.collapsed.remove(&project);
        Ok(NewTab {
            tab,
            terminal,
            pane,
        })
    }

    /// Abre una pestaña al final del panel enfocado del proyecto sin cambiar
    /// de proyecto, de foco ni de pestaña activa. Solo se ve de inmediato si
    /// ese panel estaba vacío.
    pub fn open_tab_background(
        &mut self,
        project: ProjectId,
        profile: ProfileId,
        title: impl Into<String>,
    ) -> Result<NewTab, WorkspaceError> {
        if self.project(project).is_none() {
            return Err(WorkspaceError::UnknownProject(project));
        }
        let pane = match self.layout_of(project) {
            Some(layout) => layout.focus,
            None => {
                let layout = self.new_layout();
                let pane = layout.focus;
                self.parked.insert(project, layout);
                pane
            }
        };
        let tab = self.ids.take_tab();
        let terminal = self.ids.take_terminal();
        self.panes
            .get_mut(&pane)
            .ok_or(WorkspaceError::UnknownPane(pane))?
            .push_tab_background(tab);
        self.tabs
            .insert(tab, Tab::new(project, terminal, profile, title));
        self.sidebar_order.push(tab);
        Ok(NewTab {
            tab,
            terminal,
            pane,
        })
    }

    /// Duplica una pestaña junto a la original con el mismo proyecto, perfil,
    /// títulos y directorio, pero con una terminal nueva.
    pub fn duplicate_tab(&mut self, tab: TabId) -> Result<NewTab, WorkspaceError> {
        let pane = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        let mut copy = self
            .tabs
            .get(&tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?
            .clone();
        let new_tab = self.ids.take_tab();
        let terminal = self.ids.take_terminal();
        copy.terminal_id = terminal;
        // La copia es una terminal nueva: no hereda agente ni texto pendiente.
        copy.resume = TabResume::default();
        self.tabs.insert(new_tab, copy);
        let index = self
            .pane(pane)
            .and_then(|state| state.tabs.iter().position(|id| *id == tab))
            .map_or(usize::MAX, |index| index + 1);
        self.place_tab(new_tab, pane, index)?;
        let after = self
            .sidebar_order
            .iter()
            .position(|id| *id == tab)
            .map_or(self.sidebar_order.len(), |index| index + 1);
        self.sidebar_order.insert(after, new_tab);
        Ok(NewTab {
            tab: new_tab,
            terminal,
            pane,
        })
    }

    /// Cierra una pestaña. Si su panel queda vacío y no es el último de su
    /// proyecto, colapsa. No cambia de proyecto.
    pub fn close_tab(&mut self, tab: TabId) -> Result<(), WorkspaceError> {
        let pane = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        if let Some(state) = self.panes.get_mut(&pane) {
            state.remove_tab(tab);
        }
        self.tabs.remove(&tab);
        self.sidebar_order.retain(|id| *id != tab);
        self.collapse_if_empty(pane);
        Ok(())
    }

    /// Mueve una pestaña a `index` (acotado) de otro panel de su proyecto o
    /// del mismo, y la enfoca. No toca `project_id`, `terminal_id` ni el PTY. Si el panel
    /// origen queda vacío, colapsa.
    pub fn move_tab(
        &mut self,
        tab: TabId,
        target: PaneId,
        index: usize,
    ) -> Result<(), WorkspaceError> {
        let source = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        if !self.panes.contains_key(&target) {
            return Err(WorkspaceError::UnknownPane(target));
        }
        self.check_same_project(tab, target)?;
        if let Some(state) = self.panes.get_mut(&source) {
            state.remove_tab(tab);
        }
        self.place_tab(tab, target, index)?;
        if source != target {
            self.collapse_if_empty(source);
        }
        Ok(())
    }

    /// Reordena una pestaña dentro de su panel.
    pub fn reorder_tab(&mut self, tab: TabId, index: usize) -> Result<(), WorkspaceError> {
        let pane = self
            .pane_of_tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?;
        self.move_tab(tab, pane, index)
    }

    /// Recoloca una terminal en la sidebar justo antes (o después, con
    /// `after`) de `anchor`, que debe ser del mismo proyecto. No toca los
    /// paneles. Soltarla sobre sí misma no hace nada.
    pub fn move_sidebar_tab(
        &mut self,
        tab: TabId,
        anchor: TabId,
        after: bool,
    ) -> Result<(), WorkspaceError> {
        let project = self
            .tab(tab)
            .ok_or(WorkspaceError::UnknownTab(tab))?
            .project_id;
        let anchor_project = self
            .tab(anchor)
            .ok_or(WorkspaceError::UnknownTab(anchor))?
            .project_id;
        if project != anchor_project {
            return Err(WorkspaceError::CrossProjectMove {
                tab,
                project: anchor_project,
            });
        }
        if tab == anchor {
            return Ok(());
        }
        // Se fija el orden completo del proyecto antes de mover, para que las
        // pestañas sin orden explícito no salten de sitio.
        let mut order = self.sidebar_tabs_of_project(project);
        order.retain(|id| *id != tab);
        let Some(index) = order.iter().position(|id| *id == anchor) else {
            return Err(WorkspaceError::UnknownTab(anchor));
        };
        order.insert(if after { index + 1 } else { index }, tab);
        let first = self
            .sidebar_order
            .iter()
            .position(|id| order.contains(id))
            .unwrap_or(self.sidebar_order.len());
        self.sidebar_order.retain(|id| !order.contains(id));
        let at = first.min(self.sidebar_order.len());
        self.sidebar_order.splice(at..at, order);
        Ok(())
    }

    /// Título propuesto por el shell (OSC 0/2), salvo que el usuario haya
    /// renombrado la pestaña. Devuelve `true` si cambió.
    pub fn set_tab_title(&mut self, tab: TabId, title: impl Into<String>) -> bool {
        let Some(tab) = self.tabs.get_mut(&tab) else {
            return false;
        };
        let title = title.into();
        if tab.custom_title || title.is_empty() || title == tab.title {
            return false;
        }
        tab.title = title;
        true
    }

    /// Renombra una pestaña; a partir de aquí el título del shell no la pisa.
    pub fn rename_tab(&mut self, tab: TabId, title: &str) -> Result<(), WorkspaceError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(WorkspaceError::EmptyTitle);
        }
        let tab = self.tab_mut(tab)?;
        tab.title = title.to_owned();
        tab.custom_title = true;
        Ok(())
    }

    /// Devuelve una pestaña a su título automático (nombre del perfil).
    pub fn reset_tab_title(&mut self, tab: TabId) -> Result<(), WorkspaceError> {
        let tab = self.tab_mut(tab)?;
        tab.title = tab.auto_title.clone();
        tab.custom_title = false;
        Ok(())
    }

    /// Cambia el perfil de una pestaña y su título automático.
    ///
    /// La app solo lo usa tras una elección explícita (perfil borrado o
    /// reinicio); nunca cambia el perfil de un PTY vivo por sorpresa.
    pub fn set_tab_profile(
        &mut self,
        tab: TabId,
        profile: ProfileId,
        title: &str,
    ) -> Result<(), WorkspaceError> {
        let tab = self.tab_mut(tab)?;
        tab.profile_id = profile;
        tab.auto_title = title.to_owned();
        if !tab.custom_title {
            tab.title = title.to_owned();
        }
        Ok(())
    }

    /// Registra el último directorio conocido (OSC 7). Una cadena vacía lo
    /// borra. Devuelve `true` si cambió.
    pub fn set_tab_cwd(&mut self, tab: TabId, cwd: Option<String>) -> bool {
        let Some(tab) = self.tabs.get_mut(&tab) else {
            return false;
        };
        let cwd = cwd.filter(|cwd| !cwd.trim().is_empty());
        if tab.cwd == cwd {
            return false;
        }
        tab.cwd = cwd;
        true
    }

    /// Recuerda el agente abierto en la pestaña (o lo olvida con `None`).
    /// Devuelve `true` si cambió.
    pub fn set_tab_agent(&mut self, tab: TabId, agent: Option<AgentResume>) -> bool {
        let Some(tab) = self.tabs.get_mut(&tab) else {
            return false;
        };
        if tab.resume.agent == agent {
            return false;
        }
        tab.resume.agent = agent;
        true
    }

    /// Recuerda el texto sin enviar de la pestaña. Devuelve `true` si cambió.
    pub fn set_tab_pending_input(&mut self, tab: TabId, input: Option<String>) -> bool {
        let Some(tab) = self.tabs.get_mut(&tab) else {
            return false;
        };
        let input = input.filter(|input| !input.trim().is_empty());
        if tab.resume.pending_input == input {
            return false;
        }
        tab.resume.pending_input = input;
        true
    }

    /// Extrae (y vacía) lo que había que reabrir en la pestaña.
    pub fn take_tab_resume(&mut self, tab: TabId) -> TabResume {
        self.tabs
            .get_mut(&tab)
            .map(|tab| std::mem::take(&mut tab.resume))
            .unwrap_or_default()
    }

    fn tab_mut(&mut self, tab: TabId) -> Result<&mut Tab, WorkspaceError> {
        self.tabs
            .get_mut(&tab)
            .ok_or(WorkspaceError::UnknownTab(tab))
    }

    /// Coloca una pestaña ya registrada en `pane`, la activa y la enfoca.
    fn place_tab(&mut self, tab: TabId, pane: PaneId, index: usize) -> Result<(), WorkspaceError> {
        self.panes
            .get_mut(&pane)
            .ok_or(WorkspaceError::UnknownPane(pane))?
            .insert_tab(index, tab);
        self.focus_pane(pane)
    }
}
