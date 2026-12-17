//! Proyectos de la sidebar: alta, baja, nombre, orden, perfil y pliegue.

use std::collections::BTreeSet;
use std::path::Path;

use axf_config::ProfileId;

use crate::project::{Project, ProjectHost, resolve_root};
use crate::{ProjectId, TabId, WorkspaceError};

use super::Workspace;

impl Workspace {
    /// Busca un proyecto por host y root ya normalizado.
    pub fn project_by_root(&self, host: &ProjectHost, root: &Path) -> Option<&Project> {
        self.projects
            .iter()
            .find(|project| project.host == *host && project.root == root)
    }

    /// Registra una carpeta como proyecto, al final de la sidebar.
    ///
    /// La ruta se resuelve en el dialecto del host (ver
    /// [`ProjectHost`]) y se deduplica por `(host, root)`: si ya existe, se
    /// despliega y se devuelve su ID sin tocar su perfil. Un proyecto WSL
    /// nuevo exige `default_profile`, para no arrancar un shell local con una
    /// ruta Linux.
    pub fn add_project(
        &mut self,
        root: impl AsRef<Path>,
        host: ProjectHost,
        default_profile: Option<ProfileId>,
    ) -> Result<ProjectId, WorkspaceError> {
        let root = resolve_root(root.as_ref(), &host)?;
        if let Some(existing) = self.project_by_root(&host, &root) {
            let id = existing.id;
            self.collapsed.remove(&id);
            return Ok(id);
        }
        if host.is_remote() && default_profile.is_none() {
            return Err(WorkspaceError::InvalidHost {
                message: format!("el proyecto en {} necesita un perfil propio", host.label()),
            });
        }
        let id = self.ids.take_project();
        let name = Project::suggested_name(&host, &root);
        let mut project = Project::with_host(id, root, host, name);
        project.default_profile = default_profile;
        self.projects.push(project);
        // El primer proyecto se queda con el panel en blanco.
        self.current.get_or_insert(id);
        Ok(id)
    }

    /// Elimina un proyecto, sus paneles y todas sus pestañas. Si era el
    /// actual, se muestra el siguiente de la sidebar o, si era el último, el
    /// anterior.
    ///
    /// Devuelve las pestañas destruidas para que la app cierre sus PTYs.
    pub fn remove_project(&mut self, project: ProjectId) -> Result<Vec<TabId>, WorkspaceError> {
        let index = self
            .projects
            .iter()
            .position(|entry| entry.id == project)
            .ok_or(WorkspaceError::UnknownProject(project))?;
        let next = self
            .projects
            .get(index + 1)
            .or_else(|| self.projects.get(index.checked_sub(1)?))
            .map(|entry| entry.id);
        let tabs = self.tabs_of_project(project);
        for tab in &tabs {
            self.close_tab(*tab)?;
        }
        self.discard_layout(project, next)?;
        self.projects.retain(|entry| entry.id != project);
        self.collapsed.remove(&project);
        self.dock.expanded.remove(&project);
        Ok(tabs)
    }

    /// Renombra un proyecto (solo el nombre visible).
    pub fn rename_project(&mut self, project: ProjectId, name: &str) -> Result<(), WorkspaceError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(WorkspaceError::EmptyProjectName);
        }
        let entry = self
            .projects
            .iter_mut()
            .find(|entry| entry.id == project)
            .ok_or(WorkspaceError::UnknownProject(project))?;
        entry.name = name.to_owned();
        Ok(())
    }

    /// Cambia la posición de un proyecto en la sidebar (índice acotado).
    pub fn move_project(&mut self, project: ProjectId, index: usize) -> Result<(), WorkspaceError> {
        let from = self
            .projects
            .iter()
            .position(|entry| entry.id == project)
            .ok_or(WorkspaceError::UnknownProject(project))?;
        let project = self.projects.remove(from);
        let to = index.min(self.projects.len());
        self.projects.insert(to, project);
        Ok(())
    }

    /// Coloca un proyecto justo antes (o después, con `after`) de `anchor`.
    /// Soltarlo sobre sí mismo no hace nada.
    pub fn move_project_relative(
        &mut self,
        project: ProjectId,
        anchor: ProjectId,
        after: bool,
    ) -> Result<(), WorkspaceError> {
        let position = |id: ProjectId| self.projects.iter().position(|entry| entry.id == id);
        let from = position(project).ok_or(WorkspaceError::UnknownProject(project))?;
        let target = position(anchor).ok_or(WorkspaceError::UnknownProject(anchor))?;
        if project == anchor {
            return Ok(());
        }
        let target = if after { target + 1 } else { target };
        // Al quitar el proyecto, lo que estaba detrás sube una posición.
        let index = if from < target { target - 1 } else { target };
        self.move_project(project, index)
    }

    /// Fija el perfil de las terminales nuevas del proyecto. Devuelve `true`
    /// si cambió.
    pub fn set_project_default_profile(
        &mut self,
        project: ProjectId,
        profile: Option<ProfileId>,
    ) -> bool {
        let Some(project) = self.projects.iter_mut().find(|entry| entry.id == project) else {
            return false;
        };
        if project.default_profile == profile {
            return false;
        }
        project.default_profile = profile;
        true
    }

    /// `true` si el proyecto está desplegado en la sidebar.
    pub fn is_expanded(&self, project: ProjectId) -> bool {
        !self.collapsed.contains(&project)
    }

    /// Proyectos plegados en la sidebar.
    pub fn collapsed_projects(&self) -> &BTreeSet<ProjectId> {
        &self.collapsed
    }

    /// Despliega o pliega un proyecto.
    pub fn set_expanded(
        &mut self,
        project: ProjectId,
        expanded: bool,
    ) -> Result<(), WorkspaceError> {
        if self.project(project).is_none() {
            return Err(WorkspaceError::UnknownProject(project));
        }
        if expanded {
            self.collapsed.remove(&project);
        } else {
            self.collapsed.insert(project);
        }
        Ok(())
    }

    /// Alterna el pliegue de un proyecto. Devuelve si queda desplegado.
    pub fn toggle_expanded(&mut self, project: ProjectId) -> Result<bool, WorkspaceError> {
        let expanded = !self.is_expanded(project);
        self.set_expanded(project, expanded)?;
        Ok(expanded)
    }
}
