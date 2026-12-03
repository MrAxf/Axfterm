//! Acciones «Abrir agente: …»: lanzan el CLI del agente en una pestaña nueva
//! del proyecto actual, en el panel enfocado.

use axf_agents::AgentKind;
use axf_ui::gpui::{Context, InteractiveElement, Window};

use super::WorkspaceView;
use crate::actions;

/// Registra un handler por acción de agente.
macro_rules! launch_handlers {
    ($element:expr, $cx:expr, $( $action:ty => $agent:literal ),+ $(,)?) => {
        $element
            $( .on_action($cx.listener(|this, _: &$action, window, cx| {
                this.launch_agent($agent, window, cx)
            })) )+
    };
}

impl WorkspaceView {
    /// Añade a `element` los handlers de las acciones de agente.
    pub(super) fn with_agent_actions<E: InteractiveElement>(
        element: E,
        cx: &mut Context<'_, Self>,
    ) -> E {
        launch_handlers!(element, cx,
            actions::OpenOpenCode => "opencode",
            actions::OpenCopilot => "copilot",
            actions::OpenClaudeCode => "claude-code",
            actions::OpenAntigravity => "agy",
            actions::OpenCodex => "codex",
        )
    }

    /// Lanza `agent` en el proyecto actual y en el panel enfocado.
    pub(super) fn launch_agent(
        &mut self,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let kind = AgentKind::new(agent);
        self.with_model(window, cx, |model, window, cx| {
            let pane = model.workspace.focused().pane;
            model.launch_agent(&kind, None, Some(pane), window, cx);
        });
    }
}
