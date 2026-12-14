//! Tarjeta de una terminal con agente, en las tres líneas fijas de
//! [`super::card`]: marca, título y estado; motivo de la atención, mensaje y
//! porcentaje; perfil · cwd con el tiempo en curso o la última actividad.

use std::rc::Rc;
use std::time::SystemTime;

use axf_agents::AgentState;
use axf_git::LineStat;
use axf_ui::components::Tone;
use axf_ui::gpui;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::theme;

use super::card::{
    CardChrome, context_line, detail_line, ellipsis, icon_lane, progress_strip, title_line,
};
use super::rows::{AgentBadge, TabEntry};
use crate::tab_info;

/// Tarjeta de agente en la sidebar.
#[derive(IntoElement)]
pub(crate) struct AgentCard {
    chrome: CardChrome,
    icon: &'static str,
    entry: TabEntry,
    agent: AgentBadge,
    /// Lo que tocó el agente (líneas y archivos) y qué hace el clic.
    changes: Option<(LineStat, usize, ChangesHandler)>,
}

type ChangesHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

impl AgentCard {
    pub(crate) fn new(
        id: impl Into<SharedString>,
        icon: &'static str,
        entry: TabEntry,
        agent: AgentBadge,
    ) -> Self {
        Self {
            chrome: CardChrome::new(id.into()),
            icon,
            entry,
            agent,
            changes: None,
        }
    }

    /// «+N −M en K archivos» con lo que tocó el agente; el clic abre el
    /// panel Git filtrado.
    pub(crate) fn changes(
        mut self,
        changes: Option<(LineStat, usize)>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changes =
            changes.map(|(stat, files)| (stat, files, Rc::new(handler) as ChangesHandler));
        self
    }

    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.chrome.selected = selected;
        self
    }

    pub(crate) fn focused(mut self, focused: bool) -> Self {
        self.chrome.focused = focused;
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.chrome.on_click = Some(Rc::new(handler));
        self
    }

    pub(crate) fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.chrome.on_close = Some(Rc::new(handler));
        self
    }
}

/// Texto de la segunda línea: el mensaje del agente o su estado.
fn detail_text(agent: &AgentBadge) -> String {
    match &agent.message {
        Some(message) => message.clone(),
        None => agent.state.label().to_owned(),
    }
}

impl RenderOnce for AgentCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let agent = self.agent;
        let status = tab_info::agent_status(agent.state);
        let now = SystemTime::now();
        let selected = self.chrome.selected;
        let tone_color = status.color(ui);

        let title = title_line(metrics)
            .child(icon_lane(self.icon, ui.muted, metrics))
            .child(
                ellipsis(ui.text, self.entry.title.clone())
                    .when(selected, |this| this.font_weight(FontWeight::MEDIUM)),
            )
            .when(agent.count > 1, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .px(metrics.spacing_xs())
                        .rounded(metrics.radius_full())
                        .bg(ui.ghost_hover)
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.muted)
                        .child(format!("×{}", agent.count)),
                )
            })
            .child(self.chrome.trailing(Some(status), metrics));

        // Qué pasa: motivo de la atención, mensaje del agente (o su estado) y
        // el porcentaje si lo reporta.
        let attention = agent
            .attention
            .filter(|_| agent.state == AgentState::NeedsAttention)
            .map(|kind| {
                let warning = Tone::Warning.color(ui);
                div()
                    .flex_shrink_0()
                    .px(metrics.spacing_xs())
                    .rounded(metrics.radius_sm())
                    .bg(warning.opacity(0.16))
                    .text_size(metrics.palette_meta_size())
                    .text_color(warning)
                    .font_weight(FontWeight::MEDIUM)
                    .child(capitalize(kind.label()))
            });
        let detail_color = match agent.state {
            AgentState::Error => tone_color,
            AgentState::Working | AgentState::NeedsAttention => ui.text.opacity(0.85),
            _ => ui.muted,
        };
        let detail = detail_line(metrics, metrics.palette_detail_size())
            .children(attention)
            .child(ellipsis(detail_color, detail_text(&agent)))
            .when_some(self.changes, |this, (stat, files, handler)| {
                let noun = if files == 1 { "archivo" } else { "archivos" };
                this.child(
                    div()
                        .id(SharedString::from(format!(
                            "{}-changes",
                            self.entry.tab.get()
                        )))
                        .flex()
                        .flex_shrink_0()
                        .gap(metrics.spacing_xxs())
                        .px(metrics.spacing_xs())
                        .rounded(metrics.radius_sm())
                        .cursor_pointer()
                        .hover(move |this| this.bg(ui.ghost_hover))
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.muted)
                        .child(
                            div()
                                .text_color(ui.git_added)
                                .child(format!("+{}", stat.added)),
                        )
                        .child(
                            div()
                                .text_color(ui.git_deleted)
                                .child(format!("−{}", stat.removed)),
                        )
                        .child(format!("en {files} {noun}"))
                        .tooltip(axf_ui::components::text_tooltip("Ver en el panel Git"))
                        .on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        }),
                )
            })
            .when_some(agent.progress, |this, progress| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(format!("{progress} %")),
                )
            });

        // Dónde y cuándo: tiempo en curso mientras trabaja o espera; si no,
        // la última actividad.
        let time = agent.elapsed(now).or_else(|| agent.ago(now));
        let context = context_line(metrics, ui, self.entry.context(), time);
        let progress = agent
            .progress
            .map(|value| progress_strip(value, status.tone(), metrics));

        self.chrome
            .frame(metrics, ui)
            .child(title)
            .child(detail)
            .child(context)
            .children(progress)
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::capitalize;

    #[test]
    fn capitalizes_unicode() {
        assert_eq!(capitalize("autenticación"), "Autenticación");
        assert_eq!(capitalize(""), "");
    }
}
