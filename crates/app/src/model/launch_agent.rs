//! Lanzar el CLI de un agente en una pestaña nueva.
//!
//! La pestaña arranca el shell normal del perfil (con su `--cd` en WSL) y,
//! cuando el shell está listo, se le escribe el comando del agente. Al salir
//! del agente la pestaña sigue en el shell. Cada gesto abre una pestaña nueva.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use axf_agents::{AgentKind, AgentSpec};
use axf_config::Profile;
use axf_ui::gpui::{Context, Task, Window};
use axf_workspace::{PaneId, ProjectId, TabId, TerminalId};

use super::submit_prompt::{self, SubmitError};
use super::{AppModel, TabRequest};

/// Cada cuánto se mira si el shell ya pintó su prompt.
const POLL: Duration = Duration::from_millis(50);
/// Silencio tras la primera salida que cuenta como prompt listo.
const PROMPT_QUIET: Duration = Duration::from_millis(150);
/// Tope de espera: pasado este tiempo se escribe igualmente.
const READY_TIMEOUT: Duration = Duration::from_secs(4);
/// Silencio que indica que la TUI de un agente terminó de pintarse.
const AGENT_QUIET: Duration = Duration::from_millis(1500);
/// Tope de espera a la TUI de un agente antes de escribirle.
const AGENT_TIMEOUT: Duration = Duration::from_secs(15);
/// Tope de espera a que aparezca el agente al que se envía un prompt.
const SUBMIT_TIMEOUT: Duration = Duration::from_secs(30);

/// Línea que se escribe en el shell: el override del perfil o el comando
/// base del registro.
pub(crate) fn launch_line(spec: &AgentSpec, profile: &Profile) -> String {
    spec.launch_command(profile.agent_command(spec.id.as_str()))
}

impl AppModel {
    /// Abre `kind` en una pestaña nueva del proyecto indicado o, por defecto,
    /// del actual.
    pub(crate) fn launch_agent(
        &mut self,
        kind: &AgentKind,
        project: Option<ProjectId>,
        pane: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let request = TabRequest {
            project,
            pane,
            ..TabRequest::default()
        };
        let (tab, line) = self.open_agent_tab(kind, request, window, cx)?;
        let terminal = self.workspace.tab(tab)?.terminal_id;
        self.queue_launch_line(terminal, line, cx);
        Some(tab)
    }

    /// Abre la pestaña de un agente y devuelve la línea que lo lanza, que
    /// escribe el llamador.
    pub(super) fn open_agent_tab(
        &mut self,
        kind: &AgentKind,
        request: TabRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<(TabId, String)> {
        let Some(spec) = self.agents.registry().get(kind).cloned() else {
            self.notify_warning(format!("El agente «{kind}» no existe."), cx);
            return None;
        };
        let tab = self.open_tab(request, window, cx)?;
        let tab_info = self.workspace.tab(tab)?.clone();
        let profile = self.profile(&tab_info.profile_id)?.clone();
        self.workspace.set_tab_title(tab, spec.label.clone());
        let line = launch_line(&spec, &profile);
        // Al cerrar, el historial se corta en esta línea.
        self.launched.insert(tab, line.clone());
        Some((tab, line))
    }

    /// Escribe `line` en la terminal cuando su shell termina de arrancar.
    pub(super) fn queue_launch_line(
        &mut self,
        terminal: TerminalId,
        line: String,
        cx: &mut Context<'_, Self>,
    ) {
        self.queue_launch_steps(terminal, vec![LaunchStep::Command(line)], cx);
    }

    /// Ejecuta `steps` en orden. Antes de cada paso se espera a que la
    /// terminal esté lista: salida nueva desde el paso anterior seguida de un
    /// silencio, o el tope de espera del paso. No bloquea el hilo de UI.
    pub(super) fn queue_launch_steps(
        &mut self,
        terminal: TerminalId,
        steps: Vec<LaunchStep>,
        cx: &mut Context<'_, Self>,
    ) {
        if !steps.is_empty() {
            self.run_launch_steps(terminal, steps, cx).detach();
        }
    }

    /// Como [`Self::queue_launch_steps`], con el resultado. Soltar la tarea
    /// la cancela.
    pub(super) fn run_launch_steps(
        &mut self,
        terminal: TerminalId,
        steps: Vec<LaunchStep>,
        cx: &mut Context<'_, Self>,
    ) -> Task<Result<(), SubmitError>> {
        let mut steps: VecDeque<LaunchStep> = steps.into();
        cx.spawn(async move |this, cx| {
            let mut since = Instant::now();
            let mut after_command = false;
            while let Some(step) = steps.front().cloned() {
                cx.background_executor().timer(POLL).await;
                let (quiet, timeout) = step.wait(after_command);
                let outcome = this.update(cx, |model, cx| {
                    let Some(view) = model.terminal_view(terminal).cloned() else {
                        // La pestaña se cerró o no pudo arrancar.
                        return StepOutcome::Abort;
                    };
                    let state = view.read(cx);
                    if !state.is_running() {
                        return if since.elapsed() >= timeout {
                            StepOutcome::Abort
                        } else {
                            StepOutcome::Wait
                        };
                    }
                    let mut ready = state
                        .last_output_at()
                        .is_some_and(|at| at > since && at.elapsed() >= quiet);
                    if matches!(step, LaunchStep::Submit(_)) {
                        // Sin agente el prompt acabaría ejecutándose en el
                        // shell: `submit_prompt` lo comprueba otra vez.
                        ready &= model.accepts_prompt(terminal, cx);
                    }
                    if !ready && since.elapsed() < timeout {
                        return StepOutcome::Wait;
                    }
                    match &step {
                        LaunchStep::Command(line) => state.send_command(line),
                        LaunchStep::Type(text) => {
                            view.update(cx, |view, cx| view.paste(text, cx));
                        }
                        LaunchStep::Submit(_) => {}
                    }
                    StepOutcome::Done
                });
                match outcome {
                    Ok(StepOutcome::Wait) => {}
                    Ok(StepOutcome::Done) => {
                        if let LaunchStep::Submit(text) = &step {
                            submit_prompt::submit(&this, terminal, text, cx).await?;
                        }
                        after_command = matches!(step, LaunchStep::Command(_));
                        since = Instant::now();
                        steps.pop_front();
                    }
                    Ok(StepOutcome::Abort) | Err(_) => return Err(SubmitError::NotRunning),
                }
            }
            Ok(())
        })
    }
}

/// Paso de un arranque guionizado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LaunchStep {
    /// Línea que se ejecuta (se envía con Enter).
    Command(String),
    /// Texto que se escribe sin enviar (pegado, respeta bracketed paste).
    Type(String),
    /// Prompt que se escribe en un agente y se envía.
    Submit(String),
}

impl LaunchStep {
    /// Silencio y tope de espera antes del paso. Tras lanzar un comando (un
    /// agente que arranca su TUI) se espera más antes de escribir.
    fn wait(&self, after_command: bool) -> (Duration, Duration) {
        if matches!(self, Self::Submit(_)) {
            (AGENT_QUIET, SUBMIT_TIMEOUT)
        } else if after_command && matches!(self, Self::Type(_)) {
            (AGENT_QUIET, AGENT_TIMEOUT)
        } else {
            (PROMPT_QUIET, READY_TIMEOUT)
        }
    }
}

enum StepOutcome {
    Wait,
    Done,
    Abort,
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_agents::AgentRegistry;

    fn spec(id: &str) -> AgentSpec {
        let registry = AgentRegistry::default();
        registry
            .get(&AgentKind::new(id))
            .map(|spec| (**spec).clone())
            .unwrap_or_else(|| panic!("falta {id}"))
    }

    #[test]
    fn uses_registry_command_without_override() {
        let profile = Profile::new("pwsh", "PowerShell", "pwsh.exe");
        assert_eq!(launch_line(&spec("claude-code"), &profile), "claude");
        assert_eq!(launch_line(&spec("codex"), &profile), "codex");
    }

    #[test]
    fn profile_override_wins() {
        let mut profile = Profile::new("ubuntu", "Ubuntu", "wsl.exe -d Ubuntu");
        profile
            .agent_commands
            .insert("opencode".into(), "opencode2".into());
        assert_eq!(launch_line(&spec("opencode"), &profile), "opencode2");
        assert_eq!(launch_line(&spec("copilot"), &profile), "copilot");
    }
}
