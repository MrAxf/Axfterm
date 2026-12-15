//! Datos de presentación de una pestaña, compartidos por la sidebar y las
//! tiras de pestañas: título, icono y estado.

use std::path::Path;

use axf_agents::AgentState;
use axf_ui::components::TabStatus;
use axf_ui::gpui::App;
use axf_workspace::{Tab, TabId};

use crate::icon_ids;
use crate::model::AppModel;
use crate::sidebar::detail::TabActivity;
use crate::sidebar::rows::TabEntry;

/// Construye la entrada de una pestaña.
pub(crate) fn entry(model: &AppModel, tab_id: TabId, tab: &Tab, cx: &App) -> TabEntry {
    let profile = model.profile(&tab.profile_id);
    let profile_icon = profile.and_then(|profile| profile.icon.clone());
    // La tarjeta tiene una línea fija para el contexto: el perfil se nombra
    // siempre (qué shell hay debajo), salvo si repite el título.
    // Una pestaña SSH nombra el host: el agente que corra en ella está allí.
    let profile_name = profile
        .map(|profile| match profile.ssh_host() {
            Some(_) => format!("SSH · {}", profile.name),
            None => profile.name.clone(),
        })
        .filter(|name| name.trim() != tab.title.trim());
    let view = model.terminal_view(tab.terminal_id);
    let activity = if model.terminal_error(tab.terminal_id).is_some() {
        TabActivity::Failed
    } else {
        match view.map(|view| view.read(cx)) {
            Some(view) => match view.exit_info() {
                Some(exit) => TabActivity::Exited {
                    code: exit.code,
                    success: exit.success,
                },
                // Sin sesión: el PTY no llegó a arrancar.
                None if view.program().is_none() => TabActivity::Failed,
                // Terminó sin estado de salida conocido.
                None if !view.is_running() => TabActivity::Exited {
                    code: None,
                    success: true,
                },
                None => TabActivity::Running {
                    idle_for: view.last_output_at().map(|at| at.elapsed()),
                },
            },
            None => TabActivity::Running { idle_for: None },
        }
    };
    let root = model
        .workspace
        .project(tab.project_id)
        .map(|project| project.root.clone());
    let cwd = view
        .and_then(|view| view.read(cx).cwd().cloned())
        .and_then(|cwd| relative_cwd(&cwd, root.as_deref()));
    TabEntry {
        tab: tab_id,
        title: tab.title.clone(),
        icon: profile_icon.unwrap_or_default(),
        agent: model.agents.badge(tab_id),
        activity,
        profile: profile_name,
        cwd,
    }
}

/// Directorio actual para mostrar: relativo a la raíz del proyecto, o su
/// nombre si está fuera. `None` en la raíz.
pub(crate) fn relative_cwd(cwd: &Path, root: Option<&Path>) -> Option<String> {
    if let Some(root) = root
        && let Ok(relative) = cwd.strip_prefix(root)
    {
        let relative = relative.to_string_lossy().replace('\\', "/");
        return (!relative.is_empty()).then(|| format!("./{relative}"));
    }
    cwd.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Icono a pintar: el del agente si hay uno, si no el del perfil.
pub(crate) fn icon(entry: &TabEntry) -> &'static str {
    match &entry.agent {
        Some(agent) => icon_ids::agent(&agent.icon),
        None => icon_ids::profile(Some(entry.icon.as_str()).filter(|icon| !icon.is_empty())),
    }
}

/// Estado visible de una pestaña.
pub(crate) fn status(entry: &TabEntry) -> Option<TabStatus> {
    if let Some(agent) = &entry.agent {
        return Some(agent_status(agent.state));
    }
    entry.exited().then_some(TabStatus::Stopped)
}

/// Estado de agente → indicador.
pub(crate) fn agent_status(state: AgentState) -> TabStatus {
    match state {
        AgentState::NeedsAttention => TabStatus::Attention,
        AgentState::Working => TabStatus::Working,
        AgentState::Error => TabStatus::Error,
        AgentState::Finished => TabStatus::Finished,
        AgentState::Idle => TabStatus::Idle,
        AgentState::Stopped => TabStatus::Stopped,
    }
}

#[cfg(test)]
mod tests {
    use super::relative_cwd;
    use std::path::Path;

    #[test]
    fn cwd_is_shown_relative_to_the_project() {
        let root = Path::new("/home/me/atlas");
        assert_eq!(relative_cwd(Path::new("/home/me/atlas"), Some(root)), None);
        assert_eq!(
            relative_cwd(Path::new("/home/me/atlas/src/osc"), Some(root)).as_deref(),
            Some("./src/osc")
        );
        assert_eq!(
            relative_cwd(Path::new("/tmp/build"), Some(root)).as_deref(),
            Some("build")
        );
    }
}
