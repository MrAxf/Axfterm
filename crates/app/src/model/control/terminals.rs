//! Abrir, crear, escribir, leer y cerrar terminales por petición de `axf`.

use std::path::Path;
use std::time::{Duration, Instant};

use axf_config::ProfileId;
use axf_control::server::Responder;
use axf_control::{Answer, ErrorCode, Failure, Key, NewTerminal, tab_id};
use axf_term_view::TerminalView;
use axf_ui::gpui::{AsyncApp, Context, Entity, WeakEntity, Window};
use axf_workspace::{ProjectHost, ProjectId, TabId, TerminalId};

use super::{AppModel, Outcome};
use crate::model::launch_agent::LaunchStep;
use crate::model::{CloseTarget, TabRequest};

/// Tope de espera a que arranque una terminal restaurada.
const START_TIMEOUT: Duration = Duration::from_secs(15);
/// Cada cuánto se mira si ya arrancó.
const START_POLL: Duration = Duration::from_millis(50);

/// Entrada suelta para una terminal.
pub(super) struct Input {
    pub(super) text: Option<String>,
    pub(super) keys: Vec<Key>,
}

impl AppModel {
    pub(super) fn control_open(
        &mut self,
        caller: TabId,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Outcome {
        let tab = self.control_tab(caller, Some(id))?;
        self.activate_tab(tab, window, cx);
        self.control_terminal(caller, tab, cx)
    }

    pub(super) fn control_new(
        &mut self,
        caller: TabId,
        new: NewTerminal,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Outcome {
        let run = new.run.as_deref().map(single_line).transpose()?;
        let profile = match &new.profile {
            Some(wanted) => Some(self.control_profile(wanted)?),
            None => None,
        };
        let request = self.control_request(caller, new.project.as_deref(), new.cwd, new.focus)?;
        let request = TabRequest { profile, ..request };
        let tab = self.open_tab(request, window, cx).ok_or_else(not_created)?;
        let terminal = self.check_created(tab, window, cx)?;
        if let Some(title) = new.title {
            self.rename_tab(tab, &title, cx);
        }
        if let Some(run) = run {
            self.queue_launch_line(terminal, run, cx);
        }
        self.control_terminal(caller, tab, cx)
    }

    pub(super) fn control_close(
        &mut self,
        caller: TabId,
        id: &str,
        force: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Outcome {
        let tab = self.control_tab(caller, Some(id))?;
        if !force && tab == caller {
            return Err(Failure::new(
                ErrorCode::OwnTerminal,
                "Es la terminal desde la que llamas; usa --force para cerrarla.",
            ));
        }
        if !force && !self.active_terminals(CloseTarget::Tab(tab), cx).is_empty() {
            return Err(Failure::new(
                ErrorCode::Busy,
                format!("La terminal {id} tiene algo en marcha; usa --force para cerrarla."),
            ));
        }
        self.close_tab_in_place(tab, window, cx);
        Ok(Answer::Done)
    }

    pub(super) fn control_run(
        &mut self,
        caller: TabId,
        id: &str,
        command: &str,
        responder: Responder,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let checked = single_line(command).and_then(|command| {
            let (tab, terminal) = self.control_target(caller, id)?;
            Ok((command, tab, terminal))
        });
        let (command, tab, terminal) = match checked {
            Ok(checked) => checked,
            Err(failure) => return responder.send(Err(failure)),
        };
        if let Some(view) = self.running_view(terminal, cx) {
            view.read(cx).send_command(&command);
            return responder.send(Ok(Answer::Done));
        }
        self.ensure_terminal(tab, false, window, cx);
        cx.spawn(async move |this, cx| {
            if let Err(failure) = wait_running(&this, terminal, cx).await {
                return responder.send(Err(failure));
            }
            // Recién arrancada: se espera al prompt antes de escribir.
            let steps = vec![LaunchStep::Command(command)];
            let task = this.update(cx, |model, cx| model.run_launch_steps(terminal, steps, cx));
            let sent = match task {
                Ok(task) => task.await.is_ok(),
                Err(_) => false,
            };
            responder.send(if sent {
                Ok(Answer::Done)
            } else {
                Err(not_running())
            });
        })
        .detach();
    }

    pub(super) fn control_send(
        &mut self,
        caller: TabId,
        id: &str,
        input: Input,
        responder: Responder,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (tab, terminal) = match self.control_target(caller, id) {
            Ok(target) => target,
            Err(failure) => return responder.send(Err(failure)),
        };
        self.ensure_terminal(tab, false, window, cx);
        cx.spawn(async move |this, cx| {
            let result = wait_running(&this, terminal, cx).await.map(|view| {
                view.update(cx, |view, cx| {
                    if let Some(text) = &input.text {
                        view.paste(text, cx);
                    }
                    for key in input.keys {
                        view.write(key.bytes(view.app_cursor()));
                    }
                });
                Answer::Done
            });
            responder.send(result);
        })
        .detach();
    }

    pub(super) fn control_read(
        &mut self,
        caller: TabId,
        id: Option<&str>,
        lines: Option<usize>,
        responder: Responder,
        cx: &mut Context<'_, Self>,
    ) {
        let request = self.control_tab(caller, id).and_then(|tab| {
            self.workspace
                .tab(tab)
                .and_then(|tab| self.terminal_view(tab.terminal_id))
                .and_then(|view| view.read(cx).request_text(lines))
                .ok_or_else(|| {
                    Failure::new(
                        ErrorCode::NotRunning,
                        "La terminal no ha arrancado todavía: no hay nada que leer.",
                    )
                })
        });
        let request = match request {
            Ok(request) => request,
            Err(failure) => return responder.send(Err(failure)),
        };
        cx.background_executor()
            .spawn(async move {
                let text = request.wait().await;
                responder.send(text.map(Answer::Text).ok_or_else(not_running));
            })
            .detach();
    }

    /// Pestaña y terminal a las que se refiere `id`.
    pub(super) fn control_target(
        &self,
        caller: TabId,
        id: &str,
    ) -> Result<(TabId, TerminalId), Failure> {
        let tab = self.control_tab(caller, Some(id))?;
        self.workspace
            .tab(tab)
            .map(|info| (tab, info.terminal_id))
            .ok_or_else(not_running)
    }

    /// Dónde se abre lo nuevo: valida el proyecto y el directorio.
    pub(super) fn control_request(
        &self,
        caller: TabId,
        project: Option<&str>,
        cwd: Option<String>,
        focus: bool,
    ) -> Result<TabRequest, Failure> {
        let project = self.control_project(caller, project)?;
        if let Some(cwd) = &cwd {
            self.check_cwd(project, cwd)?;
        }
        Ok(TabRequest {
            project: Some(project),
            cwd,
            background: !focus,
            ..TabRequest::default()
        })
    }

    fn check_cwd(&self, project: ProjectId, cwd: &str) -> Result<(), Failure> {
        let local = self
            .workspace
            .project(project)
            .is_none_or(|project| project.host == ProjectHost::Local);
        let valid = if local {
            Path::new(cwd).is_dir()
        } else {
            cwd.starts_with('/')
        };
        if valid {
            return Ok(());
        }
        let reason = if local {
            "no es una carpeta"
        } else {
            "debe ser una ruta absoluta del sistema del proyecto (/…)"
        };
        Err(Failure::new(
            ErrorCode::InvalidRequest,
            format!("El directorio «{cwd}» {reason}."),
        ))
    }

    fn control_profile(&self, wanted: &str) -> Result<ProfileId, Failure> {
        self.profiles()
            .find(|profile| profile.id.as_str() == wanted)
            .or_else(|| self.profiles().find(|profile| profile.name == wanted))
            .map(|profile| profile.id.clone())
            .ok_or_else(|| {
                let known: Vec<&str> = self.profiles().map(|p| p.id.as_str()).collect();
                Failure::new(
                    ErrorCode::UnknownProfile,
                    format!("No existe el perfil «{wanted}». Hay: {}.", known.join(", ")),
                )
            })
    }

    /// Terminal de una pestaña recién creada. Si no pudo arrancar, la pestaña
    /// se cierra y el motivo vuelve a quien llama.
    pub(super) fn check_created(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Result<TerminalId, Failure> {
        let terminal = self
            .workspace
            .tab(tab)
            .map(|tab| tab.terminal_id)
            .ok_or_else(not_running)?;
        let error = self
            .terminal_error(terminal)
            .map(str::to_owned)
            .or_else(|| {
                let view = self.terminal_view(terminal)?.read(cx);
                view.error().map(str::to_owned)
            });
        match error {
            None => Ok(terminal),
            Some(error) => {
                self.close_tab_in_place(tab, window, cx);
                Err(Failure::new(ErrorCode::CreateFailed, error))
            }
        }
    }

    fn running_view(
        &self,
        terminal: TerminalId,
        cx: &Context<'_, Self>,
    ) -> Option<Entity<TerminalView>> {
        self.terminal_view(terminal)
            .filter(|view| view.read(cx).is_running())
            .cloned()
    }
}

/// Espera a que la terminal esté en marcha.
async fn wait_running(
    model: &WeakEntity<AppModel>,
    terminal: TerminalId,
    cx: &mut AsyncApp,
) -> Result<Entity<TerminalView>, Failure> {
    let started = Instant::now();
    loop {
        // `Some(None)`: aún leyendo su historial.
        let view = model
            .update(cx, |model, cx| match model.terminal_view(terminal) {
                Some(_) => model.running_view(terminal, cx).map(Some),
                None if model.terminal_error(terminal).is_some() => None,
                None => Some(None),
            })
            .ok()
            .flatten();
        match view {
            Some(Some(view)) => return Ok(view),
            Some(None) if started.elapsed() < START_TIMEOUT => {
                cx.background_executor().timer(START_POLL).await;
            }
            _ => return Err(not_running()),
        }
    }
}

pub(super) fn not_running() -> Failure {
    Failure::new(ErrorCode::NotRunning, "La terminal no está en marcha.")
}

pub(super) fn not_created() -> Failure {
    Failure::new(ErrorCode::CreateFailed, "No se pudo crear la terminal.")
}

/// Fallo con la terminal a la que se refiere.
pub(super) fn about(tab: TabId, failure: Failure) -> Failure {
    Failure {
        terminal: Some(tab_id(tab.get())),
        ..failure
    }
}

/// Un comando es una sola línea: varias se ejecutarían una a una.
fn single_line(command: &str) -> Result<String, Failure> {
    let command = command.trim();
    if command.is_empty() || command.contains(['\n', '\r']) {
        return Err(Failure::new(
            ErrorCode::InvalidRequest,
            "El comando debe ser una sola línea no vacía.",
        ));
    }
    Ok(command.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_a_single_line() {
        assert_eq!(single_line(" npm test \n").as_deref(), Ok("npm test"));
        assert!(single_line("a\nb").is_err());
        assert!(single_line("  ").is_err());
    }
}
