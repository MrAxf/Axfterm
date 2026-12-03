//! Pie de la sidebar: un botón por agente que lo abre en el proyecto actual,
//! con un anillo de cuota cuando el CLI la deja en disco.

use std::time::{Duration, SystemTime};

use axf_agents::{AgentKind, Quota};
use axf_ui::components::{ControlSize, LaunchButton};
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};
use axf_ui::theme;

use super::SidebarView;
use crate::actions;
use crate::keymap::ActiveKeymap;

impl SidebarView {
    pub(super) fn render_agent_bar(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let keymap = cx.try_global::<ActiveKeymap>();
        let model = self.model.read(cx);
        let now = SystemTime::now();
        let buttons: Vec<AnyElement> = model
            .agents
            .registry()
            .specs()
            .iter()
            .filter(|spec| spec.launchable)
            .map(|spec| {
                let keys = actions::agent_launch_action(spec.id.as_str())
                    .and_then(|action| keymap.and_then(|keymap| keymap.0.display_for(action.id)));
                let quota = model.quota(&spec.id);
                let kind = spec.id.clone();
                let launcher = self.model.clone();
                LaunchButton::new(
                    format!("sidebar-agent-{}", spec.id),
                    crate::icon_ids::agent(&spec.icon),
                )
                .size(ControlSize::Md)
                .quota(quota.map(|quota| quota.used))
                .tooltip(tooltip(&spec.label, keys.as_deref(), quota, now))
                .on_click(move |_, window, cx| {
                    launch(&launcher, &kind, window, cx);
                })
                .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xxs())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .border_t_1()
            .border_color(ui.text.opacity(0.06))
            .children(buttons)
            .into_any_element()
    }
}

fn launch(
    model: &axf_ui::gpui::Entity<crate::model::AppModel>,
    kind: &AgentKind,
    window: &mut axf_ui::gpui::Window,
    cx: &mut axf_ui::gpui::App,
) {
    model.update(cx, |model, cx| {
        let pane = model.workspace.focused().pane;
        model.launch_agent(kind, None, Some(pane), window, cx);
    });
}

/// «Abrir Codex · Ctrl+Alt+Shift+5» y, si hay cuota, una segunda línea con
/// el consumo y el reinicio.
fn tooltip(label: &str, keys: Option<&str>, quota: Option<&Quota>, now: SystemTime) -> String {
    let mut text = format!("Abrir {label}");
    if let Some(keys) = keys {
        text.push_str(" · ");
        text.push_str(keys);
    }
    if let Some(quota) = quota {
        let percent = (quota.used * 100.0).round() as u32;
        text.push_str(&format!("\nCuota usada: {percent} %"));
        if let Some(left) = quota.resets_at.and_then(|at| at.duration_since(now).ok()) {
            text.push_str(&format!(" · se reinicia en {}", human(left)));
        }
    }
    text
}

/// Duración corta en español: «45 min», «3 h 20 min», «4 d 2 h».
fn human(duration: Duration) -> String {
    let minutes = duration.as_secs().div_ceil(60);
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) if minutes == 0 => format!("{hours} h"),
        (0, _) => format!("{hours} h {minutes} min"),
        (_, 0) => format!("{days} d"),
        _ => format!("{days} d {hours} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_durations() {
        assert_eq!(human(Duration::from_secs(30)), "1 min");
        assert_eq!(human(Duration::from_secs(45 * 60)), "45 min");
        assert_eq!(human(Duration::from_secs(3 * 3600)), "3 h");
        assert_eq!(human(Duration::from_secs(3 * 3600 + 20 * 60)), "3 h 20 min");
        assert_eq!(human(Duration::from_secs(4 * 86_400 + 2 * 3600)), "4 d 2 h");
    }

    #[test]
    fn tooltip_mentions_keys_and_quota() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let quota = Quota {
            used: 0.724,
            window_minutes: Some(300),
            resets_at: Some(now + Duration::from_secs(90 * 60)),
        };
        assert_eq!(
            tooltip("Codex", Some("Ctrl+Alt+Shift+5"), Some(&quota), now),
            "Abrir Codex · Ctrl+Alt+Shift+5\nCuota usada: 72 % · se reinicia en 1 h 30 min"
        );
        assert_eq!(tooltip("Gemini", None, None, now), "Abrir Gemini");
    }
}
