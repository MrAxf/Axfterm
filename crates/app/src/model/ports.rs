//! Puertos: directorio de procesos del último escaneo, pertenencia de cada
//! proceso a un proyecto y cierre del proceso dueño de un puerto.
//!
//! La tabla de sockets y su sondeo viven en `PortsView`; aquí queda lo que
//! sale del escaneo de procesos compartido con la detección de agentes.

use std::collections::HashMap;

use axf_agents::ProcessSnapshot;
use axf_containers::ownership::{self, Root};
use axf_ui::gpui::{Context, Task};
use axf_workspace::{ProjectId, TabId};

use super::AppModel;

/// Proceso tal como lo necesita la sección de puertos.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProcessSummary {
    name: String,
    cwd: Option<String>,
}

/// Procesos del último escaneo y shells de las pestañas (runtime: no se
/// persiste).
#[derive(Debug, Default)]
pub(crate) struct ProcessDirectory {
    processes: HashMap<u32, ProcessSummary>,
    parents: HashMap<u32, u32>,
    /// `pid de la shell → (proyecto, pestaña)`.
    shells: HashMap<u32, (ProjectId, TabId)>,
}

impl ProcessDirectory {
    /// Rehace el directorio desde un escaneo.
    fn observe(&mut self, snapshot: &ProcessSnapshot, shells: HashMap<u32, (ProjectId, TabId)>) {
        self.processes.clear();
        self.parents.clear();
        for process in &snapshot.processes {
            self.processes.insert(
                process.pid,
                ProcessSummary {
                    name: process.name.clone(),
                    cwd: process.cwd.clone(),
                },
            );
            if let Some(parent) = process.parent {
                self.parents.insert(process.pid, parent);
            }
        }
        self.shells = shells;
    }

    /// Dueño de `pid`: la pestaña de la que desciende o, si no cuelga de
    /// ninguna, el proyecto cuya carpeta contiene su directorio de trabajo.
    fn owner(&self, pid: u32, roots: &[Root<ProjectId>]) -> Option<PortOwner> {
        if let Some((project, tab)) =
            axf_ports::ownership::resolve(pid, &self.parents, &self.shells)
        {
            return Some(PortOwner {
                project,
                tab: Some(tab),
            });
        }
        let cwd = self.processes.get(&pid)?.cwd.as_deref()?;
        ownership::owner_of_path(cwd, roots).map(|project| PortOwner { project, tab: None })
    }
}

/// A quién pertenece el proceso dueño de un puerto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PortOwner {
    pub(crate) project: ProjectId,
    /// Pestaña de la que desciende el proceso, si la hay.
    pub(crate) tab: Option<TabId>,
}

impl AppModel {
    /// Guarda los procesos del escaneo para atribuir puertos.
    pub(super) fn observe_processes(
        &mut self,
        snapshot: &ProcessSnapshot,
        tabs: &[(TabId, Option<u32>, bool)],
    ) {
        if !self.config.ports.enabled {
            return;
        }
        let shells = tabs
            .iter()
            .filter_map(|(tab, pid, _)| {
                Some(((*pid)?, (self.workspace.tab(*tab)?.project_id, *tab)))
            })
            .collect();
        self.processes.observe(snapshot, shells);
    }

    /// Dueño del proceso `pid` (ver [`ProcessDirectory::owner`]).
    pub(crate) fn port_owner(&self, pid: u32, roots: &[Root<ProjectId>]) -> Option<PortOwner> {
        self.processes.owner(pid, roots)
    }

    /// Nombre del ejecutable de `pid`, si el último escaneo lo vio.
    pub(crate) fn process_name(&self, pid: u32) -> Option<&str> {
        self.processes
            .processes
            .get(&pid)
            .map(|process| process.name.as_str())
    }

    /// Cierra el proceso `pid` y sus descendientes en segundo plano (dentro
    /// de `distro` si es un proceso de WSL). Avisa del resultado y devuelve
    /// una tarea que termina cuando acaba.
    pub(crate) fn kill_port_process(
        &mut self,
        pid: u32,
        distro: Option<String>,
        label: String,
        cx: &mut Context<'_, Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match distro {
                        Some(distro) => axf_ports::wsl::kill(&distro, pid),
                        None => axf_ports::kill_tree(pid),
                    }
                })
                .await;
            this.update(cx, |model, cx| match result {
                Ok(()) => model.notify_info(format!("«{label}» cerrado"), None, None, cx),
                Err(error) => model.notify_warning(format!("«{label}»: {error}"), cx),
            })
            .ok();
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_agents::ProcessInfo;

    #[test]
    fn owner_prefers_the_tab_then_the_working_directory() {
        let project = ProjectId::new(1);
        let other = ProjectId::new(2);
        let tab = TabId::new(7);
        let mut server = ProcessInfo::new(30, Some(20), "node.exe", ["node"]);
        server.cwd = Some(r"C:\Otro".into());
        let mut loose = ProcessInfo::new(40, Some(1), "python.exe", ["python"]);
        loose.cwd = Some(r"C:\Otro\api".into());
        let snapshot = ProcessSnapshot::new(vec![
            ProcessInfo::new(10, None, "pwsh.exe", ["pwsh"]),
            ProcessInfo::new(20, Some(10), "npm.exe", ["npm"]),
            server,
            loose,
        ]);
        let mut directory = ProcessDirectory::default();
        directory.observe(&snapshot, HashMap::from([(10, (project, tab))]));
        let roots = [Root::new(other, r"C:\Otro")];
        assert_eq!(
            directory.owner(30, &roots),
            Some(PortOwner {
                project,
                tab: Some(tab)
            })
        );
        assert_eq!(
            directory.owner(40, &roots),
            Some(PortOwner {
                project: other,
                tab: None
            })
        );
        assert_eq!(directory.owner(99, &roots), None);
    }
}
