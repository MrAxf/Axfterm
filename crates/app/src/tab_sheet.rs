//! Ficha de una terminal: todo lo que su tarjeta o su pestaña calla
//! (agente, perfil, proyecto y rama, directorio, tiempos, cambios, progreso y
//! cuota). La comparten la ficha lateral de la sidebar y la que cae bajo una
//! pestaña; cada superficie decide cuándo y dónde mostrarla.

use std::time::SystemTime;

use axf_agents::AgentState;
use axf_ui::brand;
use axf_ui::components::{
    IconSize, ProfileIcon, ProfileIconSource, ProgressBar, StatusDot, SurfaceExt as _, TabStatus,
    quota_tone,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, Div, FontWeight, Hsla, ParentElement as _, SharedString, Styled as _, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};
use axf_workspace::ProjectId;

use crate::model::AppModel;
use crate::sidebar::detail::{DetailTone, activity_ago, activity_text, format_ago};
use crate::sidebar::rows::TabEntry;
use crate::tab_info;

/// La ficha de `entry`, de `project`, ya pintada.
pub(crate) fn render(model: &AppModel, project: ProjectId, entry: &TabEntry, cx: &App) -> Div {
    let facts = Facts::of(model, project, entry, cx);
    let mono = theme::state(cx).fonts.mono.clone();
    sheet(entry, facts, mono, theme::tokens(cx), theme::metrics(cx))
}

/// Lo que la ficha cuenta de una terminal, ya en texto.
struct Facts {
    status: TabStatus,
    state: String,
    state_color: Hsla,
    message: Option<String>,
    rows: Vec<(&'static str, Fact)>,
}

/// Valor de una fila.
enum Fact {
    Text(String),
    Mono(String),
    Changes {
        added: u32,
        removed: u32,
        files: usize,
    },
    Meter {
        used: f32,
    },
}

impl Facts {
    fn of(model: &AppModel, project: ProjectId, entry: &TabEntry, cx: &App) -> Self {
        let ui = theme::tokens(cx);
        let now = SystemTime::now();
        let tab = model.workspace.tab(entry.tab);
        let mut rows = Vec::new();

        let (status, state, state_color, message) = match &entry.agent {
            Some(agent) => {
                let status = tab_info::agent_status(agent.state);
                let color = match agent.state {
                    AgentState::Idle | AgentState::Stopped => ui.muted,
                    _ => status.color(ui),
                };
                (
                    status,
                    agent_state_label(agent.state).to_owned(),
                    color,
                    agent.message.clone(),
                )
            }
            None => {
                let (text, tone) = activity_text(&entry.activity);
                let (status, color) = match tone {
                    DetailTone::Active => (TabStatus::Running, ui.text),
                    DetailTone::Subtle => (TabStatus::Idle, ui.muted),
                    DetailTone::Muted => (TabStatus::Stopped, ui.muted),
                    DetailTone::Error => (TabStatus::Error, TabStatus::Error.color(ui)),
                };
                (status, text, color, None)
            }
        };

        if let Some(agent) = &entry.agent {
            let name = if agent.count > 1 {
                format!("{} (×{})", agent.label, agent.count)
            } else {
                agent.label.clone()
            };
            rows.push(("Agente", Fact::Text(name)));
        }
        if let Some(profile) = tab.and_then(|tab| model.profile(&tab.profile_id)) {
            rows.push(("Perfil", Fact::Text(profile.name.clone())));
        }
        if let Some(project) = model.workspace.project(project) {
            let mut text = project.name.clone();
            if let Some(branch) = model.git_branch(project.id) {
                text.push_str(" · ");
                text.push_str(&branch);
            }
            if project.host.ssh_profile().is_some() || project.host.wsl_distro().is_some() {
                text.push_str(" · ");
                text.push_str(&model.host_label(&project.host));
            }
            rows.push(("Proyecto", Fact::Text(text)));
        }
        let cwd = tab
            .and_then(|tab| model.terminal_view(tab.terminal_id))
            .and_then(|view| view.read(cx).cwd().cloned())
            .or_else(|| {
                tab.and_then(|tab| model.workspace.project(tab.project_id))
                    .map(|project| project.root.clone())
            });
        if let Some(cwd) = cwd {
            rows.push((
                "Directorio",
                Fact::Mono(breakable_path(&cwd.display().to_string())),
            ));
        }
        match &entry.agent {
            Some(agent) => {
                if let Some(elapsed) = agent.elapsed(now) {
                    rows.push(("En curso", Fact::Text(elapsed)));
                }
                if let Ok(since) = now.duration_since(agent.started_at) {
                    rows.push(("Iniciado", Fact::Text(format_ago(since))));
                }
                if let Some(ago) = agent.ago(now) {
                    rows.push(("Actividad", Fact::Text(ago)));
                }
                if let Some(progress) = agent.progress {
                    rows.push(("Progreso", Fact::Text(format!("{progress} %"))));
                }
            }
            None => {
                if let Some(ago) = activity_ago(&entry.activity) {
                    rows.push(("Actividad", Fact::Text(ago)));
                }
            }
        }
        if let Some(changes) = model.agent_changes(entry.tab) {
            let stat = changes.total();
            rows.push((
                "Cambios",
                Fact::Changes {
                    added: stat.added,
                    removed: stat.removed,
                    files: changes.files(),
                },
            ));
        }
        let quota = entry.agent.as_ref().and_then(|agent| {
            model
                .agents
                .sessions(entry.tab)
                .iter()
                .find(|session| session.spec.label == agent.label)
                .and_then(|session| model.quota(&session.spec.id))
        });
        if let Some(quota) = quota {
            rows.push(("Cuota", Fact::Meter { used: quota.used }));
        }
        Self {
            status,
            state,
            state_color,
            message,
            rows,
        }
    }
}

/// Ruta que puede partirse tras cada separador (un espacio de ancho cero),
/// no solo en los espacios.
fn breakable_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + path.len() / 8);
    for ch in path.chars() {
        out.push(ch);
        if matches!(ch, '\\' | '/') {
            out.push('\u{200B}');
        }
    }
    out
}

fn agent_state_label(state: AgentState) -> &'static str {
    match state {
        AgentState::Working => "Trabajando",
        AgentState::NeedsAttention => "Necesita atención",
        AgentState::Idle => "Inactivo",
        AgentState::Finished => "Terminado",
        AgentState::Error => "Con error",
        AgentState::Stopped => "Detenido",
    }
}

/// La ficha pintada.
fn sheet(
    entry: &TabEntry,
    facts: Facts,
    mono: SharedString,
    ui: UiTokens,
    metrics: UiMetrics,
) -> Div {
    let icon = tab_info::icon(entry);
    let lane = || {
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(metrics.icon_lg())
    };
    let header = div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .min_w_0()
        .child(
            lane().child(
                ProfileIcon::new(ProfileIconSource::Svg(icon))
                    .size(IconSize::Md)
                    .color(brand::icon_color(icon, ui.muted)),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_weight(FontWeight::SEMIBOLD)
                .child(entry.title.clone()),
        );
    let state = div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .child(lane().child(StatusDot::new(facts.status).plain()))
        .child(div().text_color(facts.state_color).child(facts.state));
    let message = facts.message.map(|message| {
        div()
            .pl(metrics.icon_lg() + metrics.spacing_xs())
            .text_color(ui.muted)
            .child(message)
    });
    let rows = facts.rows.into_iter().map(|(key, value)| {
        div()
            .flex()
            .gap(metrics.spacing_sm())
            .child(
                div()
                    .flex_shrink_0()
                    .w(metrics.sidebar_peek_key_width())
                    .text_color(ui.subtle)
                    .child(key),
            )
            .child(fact(value, &mono, ui, metrics))
    });
    div()
        .w(metrics.sidebar_peek_width())
        .flex()
        .flex_col()
        .gap(metrics.spacing_xxs())
        .p(metrics.spacing_md())
        .overlay_surface(ui, metrics)
        .text_size(metrics.text_md())
        .text_color(ui.text)
        .child(header)
        .child(state)
        .children(message)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xxs())
                .mt(metrics.spacing_sm())
                .pt(metrics.spacing_sm())
                .border_t_1()
                .border_color(ui.divider)
                .text_size(metrics.palette_detail_size())
                .children(rows),
        )
}

fn fact(value: Fact, mono: &SharedString, ui: UiTokens, metrics: UiMetrics) -> Div {
    let cell = div()
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .gap(metrics.spacing_xs());
    match value {
        Fact::Text(text) => cell.child(SharedString::from(text)),
        Fact::Mono(text) => cell
            .font_family(mono.clone())
            .child(div().min_w_0().overflow_hidden().child(text)),
        Fact::Changes {
            added,
            removed,
            files,
        } => {
            let noun = if files == 1 { "archivo" } else { "archivos" };
            cell.child(div().text_color(ui.git_added).child(format!("+{added}")))
                .child(
                    div()
                        .text_color(ui.git_deleted)
                        .child(format!("−{removed}")),
                )
                .child(
                    div()
                        .text_color(ui.subtle)
                        .child(format!("en {files} {noun}")),
                )
        }
        Fact::Meter { used } => cell
            .child(
                div()
                    .w(metrics.sidebar_peek_meter_width())
                    .child(ProgressBar::new((used * 100.0).round() as u8).tone(quota_tone(used))),
            )
            .child(format!("{} %", (used * 100.0).round() as u32))
            .when(used >= 1.0, |this| this.text_color(ui.danger)),
    }
}

#[cfg(test)]
mod tests {
    use super::breakable_path;

    #[test]
    fn paths_break_after_separators() {
        assert_eq!(breakable_path(r"C:\a\b"), "C:\\\u{200B}a\\\u{200B}b");
        assert_eq!(breakable_path("~/src"), "~/\u{200B}src");
    }
}
