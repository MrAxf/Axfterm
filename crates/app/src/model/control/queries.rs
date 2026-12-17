//! Consultas: proyectos, terminales y agentes tal como están ahora.

use axf_agents::AgentState;
use axf_control::protocol::parse_id;
use axf_control::{
    AgentInfo, AgentKindInfo, AgentStatus, Answer, ErrorCode, Failure, ProjectInfo, StatusInfo,
    TerminalInfo, TerminalState, project_id, tab_id,
};
use axf_ui::gpui::Context;
use axf_workspace::{Project, ProjectHost, ProjectId, TabId, posix_text};

use super::{AppModel, Outcome};
use crate::model::TerminalSlot;

impl AppModel {
    pub(super) fn control_status(&self, caller: TabId) -> Outcome {
        let project = self.control_project(caller, None)?;
        Ok(Answer::Status(StatusInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            terminal: tab_id(caller.get()),
            project: project_id(project.get()),
            project_name: self.project_name(project),
        }))
    }

    pub(super) fn control_projects(&self) -> Vec<ProjectInfo> {
        self.workspace
            .projects()
            .iter()
            .map(|project| {
                let tabs = self.workspace.tabs_of_project(project.id);
                ProjectInfo {
                    id: project_id(project.id.get()),
                    name: project.name.clone(),
                    host: match &project.host {
                        ProjectHost::Local => "local".to_owned(),
                        ProjectHost::Wsl { distro } => format!("wsl:{distro}"),
                        ProjectHost::Ssh { profile } => format!("ssh:{profile}"),
                    },
                    root: root_text(project),
                    current: self.workspace.current_project() == Some(project.id),
                    terminals: tabs.len(),
                    agents: tabs.iter().filter(|tab| self.agent_alive(**tab)).count(),
                }
            })
            .collect()
    }

    pub(super) fn control_terminals(
        &self,
        caller: TabId,
        project: Option<String>,
        cx: &Context<'_, Self>,
    ) -> Outcome {
        let projects: Vec<ProjectId> = match project {
            Some(project) => vec![self.control_project(caller, Some(&project))?],
            None => self.workspace.projects().iter().map(|p| p.id).collect(),
        };
        Ok(Answer::Terminals(
            projects
                .into_iter()
                .flat_map(|project| self.workspace.sidebar_tabs_of_project(project))
                .filter_map(|tab| self.terminal_info(caller, tab, cx))
                .collect(),
        ))
    }

    /// Ficha de una terminal como respuesta.
    pub(super) fn control_terminal(
        &self,
        caller: TabId,
        tab: TabId,
        cx: &Context<'_, Self>,
    ) -> Outcome {
        self.terminal_info(caller, tab, cx)
            .map(|info| Answer::Terminal(Box::new(info)))
            .ok_or_else(gone)
    }

    pub(super) fn control_kinds(&self) -> Vec<AgentKindInfo> {
        self.agents
            .registry()
            .specs()
            .iter()
            .filter(|spec| spec.launchable)
            .map(|spec| AgentKindInfo {
                id: spec.id.as_str().to_owned(),
                label: spec.label.clone(),
                command: spec.command.clone(),
            })
            .collect()
    }

    /// Proyecto por id, nombre o ruta; por defecto, el de quien llama.
    pub(super) fn control_project(
        &self,
        caller: TabId,
        wanted: Option<&str>,
    ) -> Result<ProjectId, Failure> {
        match wanted {
            Some(wanted) => find_project(self.workspace.projects(), wanted),
            None => self
                .workspace
                .tab(caller)
                .map(|tab| tab.project_id)
                .ok_or_else(gone),
        }
    }

    /// `true` si la pestaña tiene un agente vivo.
    pub(in crate::model) fn agent_alive(&self, tab: TabId) -> bool {
        self.agents
            .state(tab)
            .is_some_and(|state| state != AgentState::Stopped)
    }

    /// `true` si los procesos de la pestaña se ven desde Windows (ni WSL ni
    /// SSH).
    pub(in crate::model) fn sees_processes(&self, tab: TabId) -> bool {
        self.workspace
            .tab(tab)
            .and_then(|tab| self.profile(&tab.profile_id))
            .is_some_and(|profile| profile.wsl_distro().is_none() && profile.ssh_host().is_none())
    }

    fn project_name(&self, project: ProjectId) -> String {
        self.workspace
            .project(project)
            .map(|project| project.name.clone())
            .unwrap_or_default()
    }

    fn terminal_info(
        &self,
        caller: TabId,
        id: TabId,
        cx: &Context<'_, Self>,
    ) -> Option<TerminalInfo> {
        let tab = self.workspace.tab(id)?;
        let slot = self.terminals.get(&tab.terminal_id);
        let view = self
            .terminal_view(tab.terminal_id)
            .map(|view| view.read(cx));
        let (state, error) = match (slot, view) {
            (None, _) => (TerminalState::NotStarted, None),
            (Some(TerminalSlot::Failed(error)), _) => (TerminalState::Failed, Some(error.clone())),
            (Some(_), Some(view)) if view.is_running() => (TerminalState::Running, None),
            // Sin sesión: el PTY no llegó a arrancar.
            (Some(_), Some(view)) if view.program().is_none() => {
                (TerminalState::Failed, view.error().map(str::to_owned))
            }
            (Some(_), Some(_)) => (TerminalState::Exited, None),
            (Some(_), None) => (TerminalState::Starting, None),
        };
        Some(TerminalInfo {
            id: tab_id(id.get()),
            project: project_id(tab.project_id.get()),
            project_name: self.project_name(tab.project_id),
            title: tab.title.clone(),
            profile: tab.profile_id.as_str().to_owned(),
            cwd: tab.cwd.clone().or_else(|| {
                // Sin directorio propio arranca en la raíz del proyecto.
                self.workspace.project(tab.project_id).map(root_text)
            }),
            state,
            exit_code: view.and_then(|view| view.exit_code()),
            error,
            busy: (state == TerminalState::Running && self.sees_processes(id))
                .then(|| self.busy_tabs.contains(&id)),
            focused: self.workspace.focused().tab == Some(id),
            own: id == caller,
            quiet_ms: view
                .and_then(|view| view.last_output_at())
                .map(|at| u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX)),
            scan: self.control.scans,
            agent: self.agent_info(id),
        })
    }

    fn agent_info(&self, tab: TabId) -> Option<AgentInfo> {
        let agent = axf_agents::aggregate(self.agents.sessions(tab))?;
        let session = agent.dominant;
        Some(AgentInfo {
            kind: session.spec.id.as_str().to_owned(),
            label: session.spec.label.clone(),
            state: status(agent.state),
            attention: session.attention.map(|kind| kind.as_str().to_owned()),
            message: session.message,
            progress: session.progress,
        })
    }
}

fn gone() -> Failure {
    Failure::new(ErrorCode::UnknownTerminal, "La terminal ya no existe.")
}

fn status(state: AgentState) -> AgentStatus {
    match state {
        AgentState::Idle => AgentStatus::Idle,
        AgentState::Working => AgentStatus::Working,
        AgentState::NeedsAttention => AgentStatus::Attention,
        AgentState::Finished => AgentStatus::Finished,
        AgentState::Error => AgentStatus::Error,
        AgentState::Stopped => AgentStatus::Stopped,
    }
}

fn root_text(project: &Project) -> String {
    if project.host.is_remote() {
        posix_text(&project.root)
    } else {
        project.root.to_string_lossy().into_owned()
    }
}

fn find_project(projects: &[Project], wanted: &str) -> Result<ProjectId, Failure> {
    let by_id = parse_id('p', wanted).map(ProjectId::new);
    if let Some(project) = projects.iter().find(|project| Some(project.id) == by_id) {
        return Ok(project.id);
    }
    let path = comparable(wanted);
    if let Some(project) = projects
        .iter()
        .find(|project| comparable(&root_text(project)) == path)
    {
        return Ok(project.id);
    }
    let named: Vec<&Project> = projects
        .iter()
        .filter(|project| project.name == wanted)
        .collect();
    match named.as_slice() {
        [project] => Ok(project.id),
        [] => Err(Failure::new(
            ErrorCode::UnknownProject,
            format!("No existe el proyecto «{wanted}». Mira `axf project list`."),
        )),
        several => {
            let ids: Vec<String> = several.iter().map(|p| project_id(p.id.get())).collect();
            Err(Failure::new(
                ErrorCode::AmbiguousProject,
                format!(
                    "Hay varios proyectos «{wanted}»: usa el id ({}).",
                    ids.join(", ")
                ),
            ))
        }
    }
}

/// Ruta comparable: en Windows no importan ni la barra ni las mayúsculas; una
/// ruta POSIX se respeta.
fn comparable(path: &str) -> String {
    let posix = path.starts_with(['/', '~']);
    let path = path.replace('\\', "/");
    let path = path.trim_end_matches('/');
    if posix {
        path.to_owned()
    } else {
        path.to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn project(id: u64, name: &str, root: &str) -> Project {
        Project::new(ProjectId::new(id), PathBuf::from(root), name.into())
    }

    #[test]
    fn projects_are_found_by_id_path_or_unique_name() {
        let projects = [
            project(1, "web", r"C:\Dev\web"),
            project(2, "api", r"C:\Dev\api"),
            project(3, "api", r"D:\viejo\api"),
            Project::with_host(
                ProjectId::new(4),
                PathBuf::from("/home/me/App"),
                ProjectHost::wsl("Ubuntu"),
                "App".into(),
            ),
        ];
        let find = |wanted: &str| find_project(&projects, wanted).map(ProjectId::get);
        assert_eq!(find("p2"), Ok(2));
        assert_eq!(find("web"), Ok(1));
        assert_eq!(find("c:/dev/web/"), Ok(1));
        assert_eq!(find("/home/me/App"), Ok(4));
        let code = |wanted: &str| find(wanted).map_err(|failure| failure.code);
        assert_eq!(code("api"), Err(ErrorCode::AmbiguousProject));
        assert_eq!(code("p9"), Err(ErrorCode::UnknownProject));
        assert_eq!(code("/home/me/app"), Err(ErrorCode::UnknownProject));
    }
}
