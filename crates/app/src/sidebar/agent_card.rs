//! Tarjeta de una terminal con agente, en las dos líneas fijas de
//! [`super::card`]: marca, título y lo que tocó; punto de estado, motivo de
//! la atención, mensaje y el tiempo en curso o la última actividad.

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

use super::card::{CardChrome, ellipsis, icon_lane, label, meta_line, title_line};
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
        let tab = self.entry.tab;

        // Qué tocó el agente, compacto: «+9 −1»; el número de archivos va
        // en el tooltip y el clic abre el panel Git filtrado.
        let changes = self.changes.map(|(stat, files, handler)| {
            let noun = if files == 1 { "archivo" } else { "archivos" };
            div()
                .id(SharedString::from(format!("{}-changes", tab.get())))
                .flex()
                .flex_shrink_0()
                .gap(metrics.spacing_xxs())
                .px(metrics.spacing_xs())
                .rounded(metrics.radius_full())
                .bg(ui.ghost_hover)
                .cursor_pointer()
                .hover(move |this| this.bg(ui.ghost_active))
                .text_size(metrics.palette_meta_size())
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
                .tooltip(axf_ui::components::text_tooltip(format!(
                    "En {files} {noun} · ver en el panel Git"
                )))
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                })
        });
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
            .children(changes)
            .child(self.chrome.trailing(metrics));

        // Qué pasa: motivo de la atención y mensaje del agente (o su estado),
        // en el color del estado si pide mirar.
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
        let text_color = match agent.state {
            AgentState::Working
            | AgentState::NeedsAttention
            | AgentState::Error
            | AgentState::Finished => status.color(ui),
            AgentState::Idle | AgentState::Stopped => ui.muted,
        };
        let state_label = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .flex_1()
            .min_w_0()
            .children(attention)
            .child(label(text_color, detail_text(&agent)));

        // Cuándo: tiempo en curso mientras trabaja o espera; si no, la última
        // actividad. El porcentaje, si lo reporta, va delante.
        let time = agent.elapsed(now).or_else(|| agent.ago(now));
        let time = match (agent.progress, time) {
            (Some(progress), Some(time)) => Some(format!("{progress} %  {time}")),
            (Some(progress), None) => Some(format!("{progress} %")),
            (None, time) => time,
        };
        let meta = meta_line(metrics, ui, status, state_label, time);

        self.chrome.frame(metrics, ui).child(title).child(meta)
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
