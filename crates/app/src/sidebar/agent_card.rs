//! Tarjeta rica de una terminal con agente: marca, título, tiempo en curso,
//! motivo de la atención, mensaje, progreso y una línea de contexto con
//! perfil, directorio actual y última actividad.

use std::rc::Rc;
use std::time::SystemTime;

use axf_agents::AgentState;
use axf_ui::components::{ProgressBar, Tone};
use axf_ui::gpui;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};
use axf_ui::theme;

use super::card::{CardChrome, detail_indent, ellipsis, icon_lane};
use super::rows::{AgentBadge, TabEntry};
use crate::tab_info;

/// Tarjeta de agente en la sidebar.
#[derive(IntoElement)]
pub(crate) struct AgentCard {
    chrome: CardChrome,
    icon: &'static str,
    entry: TabEntry,
    agent: AgentBadge,
}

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
        }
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
        let elapsed = agent.elapsed(now);
        let selected = self.chrome.selected;
        let tone_color = status.color(ui);
        let indent = detail_indent(metrics);

        let title_line = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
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
            .when_some(elapsed, |this, elapsed| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(elapsed),
                )
            })
            .child(self.chrome.trailing(Some(status), metrics));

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
            _ => ui.muted,
        };
        let detail_line = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .pl(indent)
            .pr(metrics.control_height_xs())
            .text_size(metrics.palette_detail_size())
            .children(attention)
            .child(ellipsis(detail_color, detail_text(&agent)))
            .when_some(agent.progress, |this, progress| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(format!("{progress} %")),
                )
            });
        let progress = agent.progress.map(|value| {
            div()
                .pl(indent)
                .pr(metrics.control_height_xs())
                .pt(metrics.spacing_xxs())
                .child(ProgressBar::new(value).tone(status.tone()))
        });

        // Contexto: perfil · cwd · última actividad (omitida mientras trabaja).
        // La línea se reserva siempre, aunque quede vacía, para que la tarjeta
        // no cambie de alto al pasar de inactivo a trabajando.
        let ago = agent.ago(now);
        let context_text = self
            .entry
            .context(ago.as_deref())
            .unwrap_or_else(|| "\u{a0}".to_owned());
        let context = div()
            .flex()
            .min_w_0()
            .pl(indent)
            .pr(metrics.control_height_xs())
            .text_size(metrics.palette_meta_size())
            .child(ellipsis(ui.subtle, context_text));

        self.chrome
            .frame(metrics, ui)
            .child(title_line)
            .child(detail_line)
            .children(progress)
            .child(context)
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
