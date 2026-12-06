//! Acciones sobre un contenedor o un stack: las comparten el menú, los
//! botones de cada fila y los atajos de la sección.

use axf_containers::ContainerState;
use axf_ui::gpui::{Context, Task, Window};

use super::{Confirm, ContainersView, Target};
use crate::model::LifecycleCommand;

/// Acción de una fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    /// `logs -f` en una pestaña nueva.
    Logs,
    /// Shell interactiva en una pestaña nueva.
    Shell,
    /// Arranca o detiene según el estado.
    StartStop,
    /// Pausa o reanuda.
    PauseResume,
    Restart,
    /// Pide confirmación y luego `rm -f`.
    Remove,
    CopyId,
    /// Abre una URL de puerto publicado (la primera si es `None`).
    OpenPort(Option<String>),
    /// `inspect` en una pestaña nueva.
    Inspect,
    /// Asigna el contenedor al proyecto actual.
    Assign,
    /// Pide confirmación y luego `compose down` del stack.
    StackDown,
    StackStop,
    StackRestart,
}

impl ContainersView {
    /// Ejecuta `action` sobre `target`.
    pub(crate) fn run(
        &mut self,
        target: Target,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        match target {
            Target::Container { container, owner } => {
                let id = container.id.clone();
                let name = container.name.clone();
                match action {
                    RowAction::Logs | RowAction::Inspect => {
                        let inspect = action == RowAction::Inspect;
                        self.model.update(cx, |model, cx| {
                            if inspect {
                                model.run_container_command(
                                    project,
                                    format!("inspect · {name}"),
                                    &["inspect", &id],
                                    window,
                                    cx,
                                );
                            } else {
                                model.container_logs(project, &id, &name, window, cx);
                            }
                        });
                    }
                    RowAction::Shell => {
                        if container.state == ContainerState::Running {
                            self.model.update(cx, |model, cx| {
                                model.container_shell(project, id, name, window, cx)
                            });
                        }
                    }
                    RowAction::StartStop => {
                        let command = if container.state.is_active() {
                            LifecycleCommand::Stop
                        } else {
                            LifecycleCommand::Start
                        };
                        self.lifecycle(id, name, command, cx);
                    }
                    RowAction::PauseResume => {
                        let command = match container.state {
                            ContainerState::Paused => LifecycleCommand::Unpause,
                            ContainerState::Running => LifecycleCommand::Pause,
                            _ => return,
                        };
                        self.lifecycle(id, name, command, cx);
                    }
                    RowAction::Restart => self.lifecycle(id, name, LifecycleCommand::Restart, cx),
                    RowAction::Remove => {
                        self.confirm = Some(Confirm::Remove { id, name });
                        cx.notify();
                    }
                    RowAction::CopyId => {
                        self.model.update(cx, |model, cx| model.copy_text(id, cx));
                    }
                    RowAction::OpenPort(url) => {
                        let url =
                            url.or_else(|| container.ports.iter().find_map(|port| port.url()));
                        if let Some(url) = url {
                            cx.open_url(&url);
                        }
                    }
                    RowAction::Assign => {
                        if owner != Some(project) {
                            self.model.update(cx, |model, cx| {
                                model.assign_containers(&[(id, project)], cx)
                            });
                        }
                    }
                    RowAction::StackDown | RowAction::StackStop | RowAction::StackRestart => {}
                }
            }
            Target::Stack(stack) => match action {
                RowAction::Logs => {
                    self.model.update(cx, |model, cx| {
                        model.stack_logs(project, &stack, window, cx)
                    });
                }
                RowAction::StackDown => {
                    self.confirm = Some(Confirm::ComposeDown { stack: Some(stack) });
                    cx.notify();
                }
                RowAction::StackStop => {
                    let key = format!("stack:{stack}");
                    let task = self.model.update(cx, |model, cx| {
                        model.stack_lifecycle(project, &stack, "stop", "detenido", cx)
                    });
                    self.track(key, task, cx);
                }
                RowAction::StackRestart => {
                    let key = format!("stack:{stack}");
                    let task = self.model.update(cx, |model, cx| {
                        model.stack_lifecycle(project, &stack, "restart", "reiniciado", cx)
                    });
                    self.track(key, task, cx);
                }
                _ => {}
            },
        }
    }

    /// Orden de ciclo de vida en segundo plano sobre un contenedor.
    fn lifecycle(
        &mut self,
        id: String,
        name: String,
        command: LifecycleCommand,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        let task = self.model.update(cx, |model, cx| {
            model.container_lifecycle(project, vec![id.clone()], name, command, cx)
        });
        self.track(id, task, cx);
    }

    /// Marca la fila como ocupada hasta que termina `task` y refresca.
    fn track(&mut self, key: String, task: Option<Task<()>>, cx: &mut Context<'_, Self>) {
        let Some(task) = task else {
            return;
        };
        self.busy.insert(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |this, cx| {
                this.busy.remove(&key);
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    /// `compose up -d` en una pestaña del proyecto (en su raíz).
    pub(crate) fn compose_up(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        self.model.update(cx, |model, cx| {
            model.run_container_command(
                project,
                "compose up".to_owned(),
                &["compose", "up", "-d"],
                window,
                cx,
            );
        });
    }

    /// Pide confirmación para `compose down` del proyecto.
    pub(crate) fn request_compose_down(&mut self, cx: &mut Context<'_, Self>) {
        if self.project.is_some() {
            self.confirm = Some(Confirm::ComposeDown { stack: None });
            cx.notify();
        }
    }

    /// Ejecuta la acción confirmada.
    pub(super) fn accept_confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(confirm), Some(project)) = (self.confirm.take(), self.project) else {
            return;
        };
        match confirm {
            Confirm::Remove { id, name } => {
                self.lifecycle(id, name, LifecycleCommand::Remove, cx);
            }
            Confirm::ComposeDown { stack } => {
                self.model.update(cx, |model, cx| {
                    let (title, args): (String, Vec<&str>) = match &stack {
                        Some(stack) => (
                            format!("compose down · {stack}"),
                            vec!["compose", "-p", stack, "down"],
                        ),
                        None => ("compose down".to_owned(), vec!["compose", "down"]),
                    };
                    model.run_container_command(project, title, &args, window, cx);
                });
            }
        }
        cx.notify();
    }

    /// Cancela la confirmación abierta.
    pub(super) fn cancel_confirm(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }
}
