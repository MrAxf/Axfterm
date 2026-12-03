//! Lanzar el CLI de un agente en una pestaña nueva.
//!
//! La pestaña arranca el shell normal del perfil (con su `--cd` en WSL) y,
//! cuando el shell está listo, se le escribe el comando del agente. Al salir
//! del agente la pestaña sigue en el shell. Cada gesto abre una pestaña nueva.

use std::time::{Duration, Instant};

use axf_agents::{AgentKind, AgentSpec};
use axf_config::Profile;
use axf_ui::gpui::{Context, Window};
use axf_workspace::{PaneId, ProjectId, TabId, TerminalId};

use super::AppModel;

/// Cada cuánto se mira si el shell ya pintó su prompt.
const POLL: Duration = Duration::from_millis(50);
/// Silencio tras la primera salida que cuenta como prompt listo.
const PROMPT_QUIET: Duration = Duration::from_millis(150);
/// Tope de espera: pasado este tiempo se escribe igualmente.
const READY_TIMEOUT: Duration = Duration::from_secs(4);

/// Línea que se escribe en el shell: el override del perfil o el comando
/// base del registro.
pub(crate) fn launch_line(spec: &AgentSpec, profile: &Profile) -> String {
    spec.launch_command(profile.agent_command(spec.id.as_str()))
}

impl AppModel {
    /// Abre `kind` en una pestaña nueva del proyecto indicado o, por defecto,
    /// del proyecto de la pestaña enfocada.
    pub(crate) fn launch_agent(
        &mut self,
        kind: &AgentKind,
        project: Option<ProjectId>,
        pane: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let Some(spec) = self.agents.registry().get(kind).cloned() else {
            self.notify_warning(format!("El agente «{kind}» no existe."), cx);
            return None;
        };
        let tab = self.new_tab(project, None, pane, window, cx)?;
        let tab_info = self.workspace.tab(tab)?.clone();
        let profile = self.config.profile(&tab_info.profile_id)?.clone();
        self.workspace.set_tab_title(tab, spec.label.clone());
        let line = launch_line(&spec, &profile);
        self.queue_launch_line(tab_info.terminal_id, line, cx);
        Some(tab)
    }

    /// Escribe `line` en la terminal cuando su shell termina de arrancar: tras
    /// la primera salida y un breve silencio, o al agotar la espera. No
    /// bloquea el hilo de UI.
    pub(super) fn queue_launch_line(
        &mut self,
        terminal: TerminalId,
        line: String,
        cx: &mut Context<'_, Self>,
    ) {
        let started = Instant::now();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let step = this.update(cx, |model, cx| {
                    let Some(view) = model.terminal_view(terminal) else {
                        // La pestaña se cerró o no pudo arrancar.
                        return true;
                    };
                    let view = view.read(cx);
                    if !view.is_running() {
                        return started.elapsed() >= READY_TIMEOUT;
                    }
                    let ready = view
                        .last_output_at()
                        .is_some_and(|at| at.elapsed() >= PROMPT_QUIET);
                    if ready || started.elapsed() >= READY_TIMEOUT {
                        view.send_command(&line);
                        return true;
                    }
                    false
                });
                match step {
                    Ok(false) => {}
                    Ok(true) | Err(_) => break,
                }
            }
        })
        .detach();
    }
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
