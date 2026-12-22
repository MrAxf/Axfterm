//! Contenedores: engine de cada proyecto, atribución por el proceso del CLI
//! que los creó, órdenes en terminal y ciclo de vida en segundo plano.
//!
//! La lista y su sondeo viven en `ContainersView`; aquí queda lo que
//! comparten las vistas y lo que se persiste en la sesión.

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use axf_agents::ProcessTree;
use axf_containers::correlate::{self, Invocation};
use axf_containers::ownership::{self, OwnerSource, Root};
use axf_containers::{CliError, Container, Engine, cli};
use axf_ui::gpui::{ClipboardItem, Context, Window};
use axf_workspace::{ProjectId, TabId};

use super::AppModel;

/// Invocaciones recordadas como máximo.
const MAX_INVOCATIONS: usize = 64;
/// Tiempo que se recuerda una invocación terminada: el contenedor puede
/// aparecer en el siguiente refresco de la lista, no en el mismo escaneo.
const INVOCATION_TTL: Duration = Duration::from_secs(10 * 60);

/// Procesos del CLI vistos colgando de pestañas (runtime: no se persiste).
#[derive(Debug, Default)]
pub(crate) struct ContainerCliTracker {
    /// `(pid, invocación)`.
    invocations: Vec<(u32, Invocation<ProjectId>)>,
}

impl ContainerCliTracker {
    /// Registra los CLIs de contenedores bajo la shell de cada pestaña.
    fn observe(&mut self, tree: &ProcessTree<'_>, tabs: &[(ProjectId, u32)], now: SystemTime) {
        for (project, shell) in tabs {
            for process in tree.descendants(*shell) {
                if !correlate::is_cli(&process.name)
                    || !correlate::creates_containers(&process.argv)
                {
                    continue;
                }
                let started = process.start_time.unwrap_or(now);
                match self
                    .invocations
                    .iter_mut()
                    .find(|(pid, seen)| *pid == process.pid && seen.started == started)
                {
                    Some((_, seen)) => seen.last_seen = now,
                    None => self.invocations.push((
                        process.pid,
                        Invocation {
                            owner: *project,
                            argv: process.argv.clone(),
                            started,
                            last_seen: now,
                        },
                    )),
                }
            }
        }
        self.invocations.retain(|(_, seen)| {
            now.duration_since(seen.last_seen)
                .is_ok_and(|age| age < INVOCATION_TTL)
        });
        let excess = self.invocations.len().saturating_sub(MAX_INVOCATIONS);
        self.invocations.drain(..excess);
    }

    /// Invocaciones vigentes.
    pub(crate) fn invocations(&self) -> Vec<Invocation<ProjectId>> {
        self.invocations
            .iter()
            .map(|(_, invocation)| invocation.clone())
            .collect()
    }
}

/// Orden de ciclo de vida que se ejecuta sin terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LifecycleCommand {
    Start,
    Stop,
    Restart,
    Pause,
    Unpause,
    Remove,
}

/// `(orden, argumentos, verbo para el aviso)`.
const LIFECYCLE: &[(LifecycleCommand, &[&str], &str)] = &[
    (LifecycleCommand::Start, &["start"], "arrancado"),
    (LifecycleCommand::Stop, &["stop"], "detenido"),
    (LifecycleCommand::Restart, &["restart"], "reiniciado"),
    (LifecycleCommand::Pause, &["pause"], "pausado"),
    (LifecycleCommand::Unpause, &["unpause"], "reanudado"),
    (LifecycleCommand::Remove, &["rm", "-f"], "eliminado"),
];

impl LifecycleCommand {
    fn entry(self) -> (&'static [&'static str], &'static str) {
        LIFECYCLE
            .iter()
            .find(|(command, _, _)| *command == self)
            .map_or((&[], ""), |(_, args, verb)| (*args, *verb))
    }
}

impl AppModel {
    /// Engine de contenedores del proyecto (`None` si la sección está
    /// desactivada o el proyecto no existe).
    pub(crate) fn container_engine(&self, project: ProjectId) -> Option<Engine> {
        if !self.config.containers.enabled {
            return None;
        }
        let location = self.project_location(project)?;
        Some(Engine::for_location(&location, &self.config.containers.cli))
    }

    /// Raíces de todos los proyectos, para decidir la pertenencia.
    pub(crate) fn container_roots(&self) -> Vec<Root<ProjectId>> {
        self.workspace
            .projects()
            .iter()
            .map(|project| Root::new(project.id, &project.root.to_string_lossy()))
            .collect()
    }

    /// Proyecto guardado de un contenedor.
    pub(crate) fn container_owner(&self, container: &str) -> Option<ProjectId> {
        self.workspace
            .dock()
            .container_owners
            .get(container)
            .copied()
    }

    /// Invocaciones del CLI observadas, para atribuir contenedores nuevos.
    pub(crate) fn container_invocations(&self) -> Vec<Invocation<ProjectId>> {
        self.container_cli.invocations()
    }

    /// Tras leer los contenedores de `engine`: poda las asignaciones de los
    /// desaparecidos y atribuye los nuevos sin Compose al proyecto de la
    /// pestaña que lanzó su CLI.
    pub(crate) fn attribute_containers(
        &mut self,
        engine: &Engine,
        containers: &[Container],
        cx: &mut Context<'_, Self>,
    ) {
        let live: BTreeSet<String> = containers
            .iter()
            .map(|container| container.id.clone())
            .collect();
        let roots = self.container_roots();
        let unowned: Vec<&Container> = containers
            .iter()
            .filter(|container| self.container_owner(&container.id).is_none())
            .filter(|container| {
                !matches!(
                    ownership::resolve(container, &roots, None),
                    Some((_, OwnerSource::Compose))
                )
            })
            .collect();
        let invocations = self.container_invocations();
        let found = if unowned.is_empty() || invocations.is_empty() {
            Vec::new()
        } else {
            correlate::attribute(unowned, &invocations)
        };
        self.prune_container_owners(engine, &live, cx);
        if !found.is_empty() {
            self.assign_containers(&found, cx);
        }
    }

    /// Guarda asignaciones `contenedor → proyecto`.
    pub(crate) fn assign_containers(
        &mut self,
        owners: &[(String, ProjectId)],
        cx: &mut Context<'_, Self>,
    ) {
        let mut changed = false;
        for (container, project) in owners {
            changed |= self
                .workspace
                .dock_mut()
                .set_container_owner(container, *project);
        }
        if changed {
            self.changed(cx);
        }
    }

    /// Olvida las asignaciones de contenedores que ya no existen en el
    /// engine que se acaba de listar. Solo se tocan los proyectos de ese
    /// engine: otro engine (WSL nativo) tiene sus propios contenedores.
    pub(crate) fn prune_container_owners(
        &mut self,
        engine: &Engine,
        live: &BTreeSet<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let same_engine: Vec<ProjectId> = self
            .workspace
            .projects()
            .iter()
            .filter(|project| project.host.wsl_distro() == engine.distro())
            .map(|project| project.id)
            .collect();
        let changed = self
            .workspace
            .dock_mut()
            .retain_containers(|id, project| !same_engine.contains(&project) || live.contains(id));
        if changed {
            self.changed(cx);
        }
    }

    /// Stacks de Compose plegados.
    pub(crate) fn collapsed_stacks(&self) -> &BTreeSet<String> {
        &self.workspace.dock().collapsed_stacks
    }

    /// Pliega o despliega un stack.
    pub(crate) fn set_stack_collapsed(
        &mut self,
        stack: &str,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let stacks = &mut self.workspace.dock_mut().collapsed_stacks;
        let changed = if collapsed {
            stacks.insert(stack.to_owned())
        } else {
            stacks.remove(stack)
        };
        if changed {
            self.changed(cx);
        }
    }

    /// Abre una pestaña del proyecto y escribe en ella `cli args…`.
    pub(crate) fn run_container_command(
        &mut self,
        project: ProjectId,
        title: String,
        args: &[&str],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let engine = self.container_engine(project)?;
        let tab = self.new_tab_in(Some(project), None, None, None, window, cx)?;
        let terminal = self.workspace.tab(tab)?.terminal_id;
        self.workspace.set_tab_title(tab, title);
        self.queue_launch_line(terminal, engine.line(args), cx);
        self.changed(cx);
        Some(tab)
    }

    /// Pestaña nueva con `logs -f` del contenedor.
    pub(crate) fn container_logs(
        &mut self,
        project: ProjectId,
        id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let tail = self.config.containers.logs_tail.to_string();
        self.run_container_command(
            project,
            format!("logs · {name}"),
            &["logs", "-f", "--tail", &tail, id],
            window,
            cx,
        );
    }

    /// Pestaña nueva con `compose -p <stack> logs -f`.
    pub(crate) fn stack_logs(
        &mut self,
        project: ProjectId,
        stack: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let tail = self.config.containers.logs_tail.to_string();
        self.run_container_command(
            project,
            format!("logs · {stack}"),
            &["compose", "-p", stack, "logs", "-f", "--tail", &tail],
            window,
            cx,
        );
    }

    /// Shell interactiva dentro del contenedor: `bash` si existe, si no `sh`.
    /// La comprobación corre en segundo plano antes de abrir la pestaña.
    pub(crate) fn container_shell(
        &mut self,
        project: ProjectId,
        id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(engine) = self.container_engine(project) else {
            return;
        };
        let window_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let probe_id = id.clone();
            let shell = cx
                .background_executor()
                .spawn(async move {
                    let probe = cli::run(
                        &engine,
                        &["exec", &probe_id, "sh", "-c", "command -v bash"],
                        cli::QUERY_TIMEOUT,
                    );
                    match probe {
                        Ok(out) if !out.trim().is_empty() => "bash",
                        _ => "sh",
                    }
                })
                .await;
            window_handle
                .update(cx, |_, window, cx| {
                    this.update(cx, |model, cx| {
                        model.run_container_command(
                            project,
                            format!("shell · {name}"),
                            &["exec", "-it", &id, shell],
                            window,
                            cx,
                        );
                    })
                })
                .ok();
        })
        .detach();
    }

    /// Ejecuta una orden de ciclo de vida sin terminal. Avisa del resultado
    /// y devuelve una tarea que termina cuando acaba (la vista refresca).
    pub(crate) fn container_lifecycle(
        &mut self,
        project: ProjectId,
        target: Vec<String>,
        label: String,
        command: LifecycleCommand,
        cx: &mut Context<'_, Self>,
    ) -> Option<axf_ui::gpui::Task<()>> {
        let engine = self.container_engine(project)?;
        let (args, verb) = command.entry();
        let mut argv: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        argv.extend(target);
        Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                    cli::run(&engine, &argv, cli::ACTION_TIMEOUT)
                })
                .await;
            this.update(cx, |model, cx| match result {
                Ok(_) => model.notify_success(format!("«{label}» {verb}"), None, cx),
                Err(error) => model.notify_warning(lifecycle_error(&label, &error), cx),
            })
            .ok();
        }))
    }

    /// Orden de Compose de un stack sin terminal (`restart`, `stop`).
    pub(crate) fn stack_lifecycle(
        &mut self,
        project: ProjectId,
        stack: &str,
        subcommand: &'static str,
        verb: &'static str,
        cx: &mut Context<'_, Self>,
    ) -> Option<axf_ui::gpui::Task<()>> {
        let engine = self.container_engine(project)?;
        let stack = stack.to_owned();
        Some(cx.spawn(async move |this, cx| {
            let name = stack.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    cli::run(
                        &engine,
                        &["compose", "-p", &name, subcommand],
                        cli::ACTION_TIMEOUT,
                    )
                })
                .await;
            this.update(cx, |model, cx| match result {
                Ok(_) => model.notify_success(format!("Stack «{stack}» {verb}"), None, cx),
                Err(error) => model.notify_warning(lifecycle_error(&stack, &error), cx),
            })
            .ok();
        }))
    }

    /// Copia un texto (id del contenedor) al portapapeles.
    pub(crate) fn copy_text(&mut self, text: String, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// Registra los CLIs de contenedores del escaneo de procesos.
    pub(super) fn observe_container_cli(
        &mut self,
        tree: &ProcessTree<'_>,
        tabs: &[(TabId, Option<u32>, bool)],
    ) {
        if !self.config.containers.enabled {
            return;
        }
        let shells: Vec<(ProjectId, u32)> = tabs
            .iter()
            .filter_map(|(tab, pid, _)| Some((self.workspace.tab(*tab)?.project_id, (*pid)?)))
            .collect();
        self.container_cli.observe(tree, &shells, SystemTime::now());
    }
}

fn lifecycle_error(label: &str, error: &CliError) -> String {
    match error {
        CliError::Failed(detail) => format!("«{label}»: {detail}"),
        other => format!("«{label}»: {other}. {}", other.detail()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_agents::{ProcessInfo, ProcessSnapshot};

    #[test]
    fn tracker_keeps_creating_invocations_under_tabs() {
        let now = SystemTime::now();
        let snapshot = ProcessSnapshot::new(vec![
            ProcessInfo::new(10, None, "pwsh.exe", ["pwsh"]),
            ProcessInfo::new(11, Some(10), "docker.exe", ["docker", "run", "alpine"])
                .started_at(now),
            ProcessInfo::new(12, Some(10), "docker.exe", ["docker", "ps"]),
            ProcessInfo::new(20, None, "docker.exe", ["docker", "run", "x"]),
        ]);
        let tree = snapshot.tree();
        let project = ProjectId::new(3);
        let mut tracker = ContainerCliTracker::default();
        tracker.observe(&tree, &[(project, 10)], now);
        tracker.observe(&tree, &[(project, 10)], now + Duration::from_secs(2));
        let invocations = tracker.invocations();
        assert_eq!(invocations.len(), 1);
        assert_eq!(invocations[0].owner, project);
        assert_eq!(invocations[0].last_seen, now + Duration::from_secs(2));
        tracker.observe(&tree, &[], now + INVOCATION_TTL + Duration::from_secs(3));
        assert!(tracker.invocations().is_empty());
    }

    #[test]
    fn lifecycle_table_covers_every_command() {
        for command in [
            LifecycleCommand::Start,
            LifecycleCommand::Stop,
            LifecycleCommand::Restart,
            LifecycleCommand::Pause,
            LifecycleCommand::Unpause,
            LifecycleCommand::Remove,
        ] {
            let (args, verb) = command.entry();
            assert!(!args.is_empty() && !verb.is_empty(), "{command:?}");
        }
    }
}
