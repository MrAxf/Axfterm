//! Operaciones de alto nivel sobre pestañas, paneles y proyectos.
//!
//! Cada operación deja el workspace válido, emite el foco que corresponda y
//! programa el guardado. Los errores del modelo se muestran como aviso.

use std::path::PathBuf;

use axf_config::ProfileId;
use axf_ui::gpui::{Context, Window};
use axf_workspace::{Branch, Direction, PaneId, ProjectHost, ProjectId, SplitAxis, TabId};

use super::{AppModel, ModelEvent};
use crate::panes::drop_zone::DropZone;

impl AppModel {
    /// Abre una terminal nueva.
    ///
    /// - `project`: por defecto el de la pestaña enfocada, luego el primero; si
    ///   no hay ninguno se crea uno en la carpeta personal.
    /// - `profile`: por defecto el del proyecto, luego el global.
    pub(crate) fn new_tab(
        &mut self,
        project: Option<ProjectId>,
        profile: Option<ProfileId>,
        pane: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        self.new_tab_in(project, profile, pane, None, window, cx)
    }

    /// Como [`Self::new_tab`], arrancando en `cwd` (ruta local o POSIX en
    /// WSL) en vez de la raíz del proyecto.
    pub(crate) fn new_tab_in(
        &mut self,
        project: Option<ProjectId>,
        profile: Option<ProfileId>,
        pane: Option<PaneId>,
        cwd: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let project = match project
            .or_else(|| self.workspace.current_project())
            .or_else(|| self.workspace.projects().first().map(|project| project.id))
        {
            Some(project) => project,
            None => self.add_home_project(cx)?,
        };
        let project_profile = self
            .workspace
            .project(project)
            .and_then(|project| project.default_profile.clone());
        let Some(profile) = self
            .profile_or_default(profile.as_ref().or(project_profile.as_ref()))
            .cloned()
        else {
            self.notify_warning(
                "No hay perfiles configurados. Añade uno en Ajustes › Perfiles.",
                cx,
            );
            return None;
        };
        match self
            .workspace
            .open_tab(project, profile.id.clone(), profile.name.clone(), pane)
        {
            Ok(new) => {
                // El proyecto existe: `set_expanded` solo falla con ids desconocidos.
                let _ = self.workspace.set_expanded(project, true);
                if cwd.is_some() {
                    self.workspace.set_tab_cwd(new.tab, cwd);
                }
                self.ensure_terminal(new.tab, true, window, cx);
                cx.emit(ModelEvent::FocusTerminal(new.terminal));
                self.changed(cx);
                Some(new.tab)
            }
            Err(error) => {
                self.notify_warning(error.to_string(), cx);
                None
            }
        }
    }

    /// Enfoca una pestaña (y su panel) y limpia sus alertas.
    pub(crate) fn activate_tab(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.workspace.focus_tab(tab).is_err() {
            return;
        }
        self.acknowledge_tab(tab);
        self.ensure_terminal(tab, true, window, cx);
        if let Some(terminal) = self.workspace.tab(tab).map(|tab| tab.terminal_id) {
            cx.emit(ModelEvent::FocusTerminal(terminal));
        }
        self.changed(cx);
    }

    /// Enfoca un panel y su pestaña activa.
    pub(crate) fn activate_pane(
        &mut self,
        pane: PaneId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.workspace.focus_pane(pane).is_err() {
            return;
        }
        match self.workspace.focused().tab {
            Some(tab) => self.activate_tab(tab, window, cx),
            None => self.changed(cx),
        }
    }

    /// Cierra una pestaña y su terminal.
    pub(crate) fn close_tab(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(terminal) = self.workspace.tab(tab).map(|tab| tab.terminal_id) else {
            return;
        };
        if let Err(error) = self.workspace.close_tab(tab) {
            self.notify_warning(error.to_string(), cx);
            return;
        }
        self.drop_terminal(terminal, cx);
        self.agents.forget(tab);
        self.forget_resume(tab);
        self.refocus(window, cx);
    }

    /// Pone un nombre manual a una pestaña; un nombre vacío vuelve al
    /// automático (el del perfil).
    pub(crate) fn rename_tab(&mut self, tab: TabId, title: &str, cx: &mut Context<'_, Self>) {
        let result = if title.trim().is_empty() {
            self.workspace.reset_tab_title(tab)
        } else {
            self.workspace.rename_tab(tab, title)
        };
        match result {
            Ok(()) => self.changed(cx),
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Quita el nombre manual de una pestaña.
    pub(crate) fn reset_tab_title(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        self.rename_tab(tab, "", cx);
    }

    /// Pestaña siguiente (`delta = 1`) o anterior (`-1`) del panel enfocado.
    pub(crate) fn cycle_tab(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let focus = self.workspace.focused();
        let Some(pane) = self.workspace.pane(focus.pane) else {
            return;
        };
        let len = pane.tabs.len() as isize;
        if len == 0 {
            return;
        }
        let index = pane.active_index().unwrap_or(0) as isize;
        let next = (index + delta).rem_euclid(len) as usize;
        if let Some(tab) = pane.tabs.get(next).copied() {
            self.activate_tab(tab, window, cx);
        }
    }

    /// Divide el panel enfocado y abre en el nuevo una terminal del mismo
    /// proyecto y perfil.
    pub(crate) fn split_focused(
        &mut self,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let focus = self.workspace.focused();
        let source = focus.tab.and_then(|tab| self.workspace.tab(tab)).cloned();
        let pane = match self
            .workspace
            .split_pane(focus.pane, axis, Branch::Second, None)
        {
            Ok(pane) => pane,
            Err(error) => {
                self.notify_warning(error.to_string(), cx);
                return;
            }
        };
        let (project, profile) = match source {
            Some(tab) => (Some(tab.project_id), Some(tab.profile_id)),
            None => (None, None),
        };
        if self
            .new_tab(project, profile, Some(pane), window, cx)
            .is_none()
        {
            // Sin terminal el panel nuevo quedaría vacío: se deshace.
            let _ = self.workspace.close_pane(pane);
            self.changed(cx);
        }
    }

    /// Suelta una pestaña arrastrada sobre el cuerpo de un panel.
    pub(crate) fn drop_tab_on_pane(
        &mut self,
        tab: TabId,
        target: PaneId,
        zone: DropZone,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let result = match zone {
            DropZone::Center => {
                if self.workspace.pane_of_tab(tab) == Some(target) {
                    return;
                }
                self.workspace.move_tab(tab, target, usize::MAX).map(|_| ())
            }
            edge => {
                let (axis, side) = match edge {
                    DropZone::Left => (SplitAxis::Horizontal, Branch::First),
                    DropZone::Right => (SplitAxis::Horizontal, Branch::Second),
                    DropZone::Top => (SplitAxis::Vertical, Branch::First),
                    DropZone::Bottom | DropZone::Center => (SplitAxis::Vertical, Branch::Second),
                };
                self.workspace
                    .split_pane(target, axis, side, Some(tab))
                    .map(|_| ())
            }
        };
        if let Err(error) = result {
            self.notify_warning(error.to_string(), cx);
            return;
        }
        self.activate_tab(tab, window, cx);
    }

    /// Mueve una pestaña a una posición de la tira de un panel.
    pub(crate) fn drop_tab_on_strip(
        &mut self,
        tab: TabId,
        target: PaneId,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let result = if self.workspace.pane_of_tab(tab) == Some(target) {
            self.workspace.reorder_tab(tab, index).map(|_| ())
        } else {
            self.workspace.move_tab(tab, target, index).map(|_| ())
        };
        if let Err(error) = result {
            self.notify_warning(error.to_string(), cx);
            return;
        }
        self.activate_tab(tab, window, cx);
    }

    /// Mueve la pestaña enfocada al siguiente panel (en orden de layout).
    pub(crate) fn move_tab_next_pane(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let focus = self.workspace.focused();
        let Some(tab) = focus.tab else {
            return;
        };
        let leaves = self.workspace.layout().leaves();
        let Some(index) = leaves.iter().position(|pane| *pane == focus.pane) else {
            return;
        };
        if leaves.len() < 2 {
            return;
        }
        let target = leaves[(index + 1) % leaves.len()];
        self.drop_tab_on_pane(tab, target, DropZone::Center, window, cx);
    }

    /// Cierra un panel y sus terminales.
    pub(crate) fn close_pane(
        &mut self,
        pane: PaneId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match self.workspace.close_pane(pane) {
            Ok(closed) => {
                for tab in closed {
                    self.agents.forget(tab);
                }
                self.drop_orphan_terminals(cx);
                self.refocus(window, cx);
            }
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Enfoca el panel vecino.
    pub(crate) fn focus_direction(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let pane = self.workspace.focused().pane;
        if let Some(target) = self.workspace.neighbor(pane, direction) {
            self.activate_pane(target, window, cx);
        }
    }

    /// Ajusta la proporción de un split.
    pub(crate) fn set_split_ratio(
        &mut self,
        path: &[Branch],
        ratio: f32,
        cx: &mut Context<'_, Self>,
    ) {
        if self.workspace.set_split_ratio(path, ratio) {
            self.changed(cx);
        }
    }

    /// Añade una carpeta local como proyecto y abre una terminal si está vacío.
    pub(crate) fn add_local_project(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let root = if root.is_file() {
            root.parent().map(PathBuf::from).unwrap_or(root)
        } else {
            root
        };
        match self.workspace.add_project(&root, ProjectHost::Local, None) {
            Ok(project) => self.open_if_empty(project, window, cx),
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Añade una carpeta de una distro WSL como proyecto.
    pub(crate) fn add_wsl_project(
        &mut self,
        distro: String,
        root: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(profile) = self
            .profiles()
            .find(|profile| profile.wsl_distro().as_deref() == Some(distro.as_str()))
            .map(|profile| profile.id.clone())
        else {
            self.notify_warning(
                format!("No hay un perfil de WSL para «{distro}» en config.toml."),
                cx,
            );
            return;
        };
        match self
            .workspace
            .add_project(&root, ProjectHost::wsl(distro), Some(profile))
        {
            Ok(project) => self.open_if_empty(project, window, cx),
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Añade un proyecto remoto que entra con el perfil SSH `profile` en la
    /// carpeta `root` (`~`, `~/app`, `/srv/app`). Varios proyectos pueden
    /// compartir perfil.
    pub(crate) fn add_ssh_project(
        &mut self,
        profile: ProfileId,
        root: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(name) = self
            .profile(&profile)
            .filter(|profile| profile.ssh_host().is_some())
            .map(|profile| profile.name.clone())
        else {
            self.notify_warning(format!("No hay un perfil SSH «{profile}»."), cx);
            return;
        };
        // Como en local y WSL, el proyecto se llama como su carpeta; solo la
        // raíz (o `~`, en proyectos antiguos) toma el nombre del perfil.
        let unnamed = matches!(root.trim_end_matches('/'), "~" | "");
        let before = self.workspace.projects().len();
        match self
            .workspace
            .add_project(&root, ProjectHost::ssh(profile.clone()), Some(profile))
        {
            Ok(project) => {
                if unnamed && self.workspace.projects().len() > before {
                    let _ = self.workspace.rename_project(project, &name);
                }
                self.open_if_empty(project, window, cx);
            }
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Quita un proyecto y cierra sus terminales.
    pub(crate) fn remove_project(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match self.workspace.remove_project(project) {
            Ok(closed) => {
                for tab in closed {
                    self.agents.forget(tab);
                }
                self.drop_orphan_terminals(cx);
                self.refocus(window, cx);
            }
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Pliega o despliega un proyecto en la sidebar.
    pub(crate) fn toggle_project(&mut self, project: ProjectId, cx: &mut Context<'_, Self>) {
        if self.workspace.toggle_expanded(project).is_ok() {
            self.changed(cx);
        }
    }

    /// Coloca un proyecto antes (o después) de otro en la sidebar.
    pub(crate) fn move_project(
        &mut self,
        project: ProjectId,
        anchor: ProjectId,
        after: bool,
        cx: &mut Context<'_, Self>,
    ) {
        match self.workspace.move_project_relative(project, anchor, after) {
            Ok(()) => self.changed(cx),
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    /// Coloca una terminal antes (o después) de otra del mismo proyecto en
    /// la sidebar. No toca los paneles.
    pub(crate) fn move_sidebar_tab(
        &mut self,
        tab: TabId,
        anchor: TabId,
        after: bool,
        cx: &mut Context<'_, Self>,
    ) {
        match self.workspace.move_sidebar_tab(tab, anchor, after) {
            Ok(()) => self.changed(cx),
            Err(error) => self.notify_warning(error.to_string(), cx),
        }
    }

    fn open_if_empty(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // El proyecto existe: `set_expanded` solo falla con ids desconocidos.
        let _ = self.workspace.set_expanded(project, true);
        if self.workspace.project_has_tabs(project) {
            if let Some(tab) = self.workspace.tabs_of_project(project).first().copied() {
                self.activate_tab(tab, window, cx);
            }
        } else {
            self.new_tab(Some(project), None, None, window, cx);
        }
        self.changed(cx);
    }

    fn add_home_project(&mut self, cx: &mut Context<'_, Self>) -> Option<ProjectId> {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        match self.workspace.add_project(&home, ProjectHost::Local, None) {
            Ok(project) => Some(project),
            Err(error) => {
                self.notify_warning(error.to_string(), cx);
                None
            }
        }
    }

    /// Suelta las terminales cuya pestaña ya no existe.
    fn drop_orphan_terminals(&mut self, cx: &mut Context<'_, Self>) {
        self.prune_askpass();
        let live: Vec<_> = self
            .workspace
            .tabs()
            .map(|(_, tab)| tab.terminal_id)
            .collect();
        let orphans: Vec<_> = self
            .terminal_ids()
            .filter(|terminal| !live.contains(terminal))
            .collect();
        for terminal in orphans {
            self.drop_terminal(terminal, cx);
        }
    }

    /// Devuelve el foco a la pestaña que el workspace considere enfocada.
    fn refocus(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.workspace.focused().tab {
            Some(tab) => self.activate_tab(tab, window, cx),
            None => self.changed(cx),
        }
    }
}
