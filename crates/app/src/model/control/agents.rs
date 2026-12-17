//! Lanzar agentes y enviarles prompts por petición de `axf`.

use axf_control::server::Responder;
use axf_control::{ErrorCode, Failure, NewAgent};
use axf_ui::gpui::{Context, Task, Window};
use axf_workspace::TabId;

use super::AppModel;
use super::terminals::{about, not_created, not_running};
use crate::model::launch_agent::LaunchStep;
use crate::model::submit_prompt::{self, SubmitError};

/// Envío de un prompt en curso.
type Sending = Task<Result<(), SubmitError>>;

impl AppModel {
    pub(super) fn control_start_agent(
        &mut self,
        caller: TabId,
        new: NewAgent,
        responder: Responder,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match self.start_agent(caller, new, window, cx) {
            Ok((tab, sending)) => respond_when_sent(caller, tab, sending, responder, cx),
            Err(failure) => responder.send(Err(failure)),
        }
    }

    fn start_agent(
        &mut self,
        caller: TabId,
        new: NewAgent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Result<(TabId, Option<Sending>), Failure> {
        let kind = self
            .agents
            .registry()
            .lookup(&new.kind)
            .filter(|spec| spec.launchable)
            .map(|spec| spec.id.clone())
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::UnknownAgent,
                    format!(
                        "No existe el agente «{}». Mira `axf agent kinds`.",
                        new.kind
                    ),
                )
            })?;
        let prompt = new.prompt.as_deref().map(checked_prompt).transpose()?;
        let request = self.control_request(caller, new.project.as_deref(), new.cwd, new.focus)?;
        let (tab, line) = self
            .open_agent_tab(&kind, request, window, cx)
            .ok_or_else(not_created)?;
        let terminal = self.check_created(tab, window, cx)?;
        if let Some(title) = new.title {
            self.rename_tab(tab, &title, cx);
        }
        let Some(prompt) = prompt else {
            self.queue_launch_line(terminal, line, cx);
            return Ok((tab, None));
        };
        let steps = vec![LaunchStep::Command(line), LaunchStep::Submit(prompt)];
        Ok((tab, Some(self.run_launch_steps(terminal, steps, cx))))
    }

    pub(super) fn control_prompt(
        &mut self,
        caller: TabId,
        id: &str,
        text: &str,
        responder: Responder,
        cx: &mut Context<'_, Self>,
    ) {
        let target = checked_prompt(text).and_then(|text| {
            let (tab, terminal) = self.control_target(caller, id)?;
            if tab == caller {
                return Err(Failure::new(
                    ErrorCode::OwnTerminal,
                    "Es tu propia terminal: un agente no se envía prompts a sí mismo.",
                ));
            }
            Ok((text, tab, terminal))
        });
        let (text, tab, terminal) = match target {
            Ok(target) => target,
            Err(failure) => return responder.send(Err(failure)),
        };
        let sending =
            cx.spawn(async move |this, cx| submit_prompt::submit(&this, terminal, &text, cx).await);
        respond_when_sent(caller, tab, Some(sending), responder, cx);
    }
}

/// Responde con la ficha de la terminal cuando el prompt se ha enviado.
fn respond_when_sent(
    caller: TabId,
    tab: TabId,
    sending: Option<Sending>,
    responder: Responder,
    cx: &mut Context<'_, AppModel>,
) {
    cx.spawn(async move |this, cx| {
        let sent = match sending {
            Some(sending) => sending.await.map_err(|error| about(tab, failure(error))),
            None => Ok(()),
        };
        let result = sent.and_then(|()| {
            this.update(cx, |model, cx| model.control_terminal(caller, tab, cx))
                .unwrap_or_else(|_| Err(not_running()))
        });
        responder.send(result);
    })
    .detach();
}

fn failure(error: SubmitError) -> Failure {
    match error {
        SubmitError::NotRunning => not_running(),
        SubmitError::NoAgent { screen } => Failure {
            screen: Some(screen),
            ..Failure::new(
                ErrorCode::NoAgent,
                "No hay un agente en marcha en la terminal: el prompt no se ha escrito.",
            )
        },
        SubmitError::Blocked => Failure::new(
            ErrorCode::AgentBlocked,
            "El agente pide algo al usuario: el prompt no se ha escrito.",
        ),
        SubmitError::NotAccepted { screen } => Failure {
            screen: Some(screen),
            ..Failure::new(
                ErrorCode::PromptNotAccepted,
                "El agente no mostró el prompt (¿hay un diálogo abierto?): no se ha pulsado Enter.",
            )
        },
    }
}

fn checked_prompt(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Failure::new(
            ErrorCode::InvalidRequest,
            "El prompt está vacío.",
        ));
    }
    Ok(text.to_owned())
}
