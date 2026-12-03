//! Fila rica de una terminal con agente: dos líneas con marca, título, tiempo
//! en curso, motivo de la atención, mensaje y progreso.

use std::rc::Rc;
use std::time::SystemTime;

use axf_agents::AgentState;
use axf_ui::components::{
    ControlSize, IconButton, IconSize, ProfileIcon, ProfileIconSource, ProgressBar, StatusDot, Tone,
};
use axf_ui::gpui;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    transparent_black,
};
use axf_ui::{brand, icons, theme};

use super::rows::AgentBadge;
use crate::tab_info;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Tarjeta de agente en la sidebar.
#[derive(IntoElement)]
pub(crate) struct AgentCard {
    id: SharedString,
    title: SharedString,
    icon: &'static str,
    agent: AgentBadge,
    selected: bool,
    focused: bool,
    on_click: Option<Handler>,
    on_close: Option<Handler>,
}

impl AgentCard {
    pub(crate) fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        icon: &'static str,
        agent: AgentBadge,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon,
            agent,
            selected: false,
            focused: false,
            on_click: None,
            on_close: None,
        }
    }

    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub(crate) fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub(crate) fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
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
        let group = SharedString::from(format!("{}-group", self.id));
        let lane = metrics.icon_lg();
        let elapsed = agent.elapsed(SystemTime::now());
        let selected = self.selected;
        let tone_color = status.color(ui);

        let icon_color = brand::icon_color(self.icon, ui.muted);
        let icon = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(lane)
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(self.icon))
                    .size(IconSize::Md)
                    .color(icon_color),
            );

        // Carril final: estado; cede el sitio al cierre en hover.
        let close = self.on_close.clone().map(|handler| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group.clone(), |this| this.opacity(1.0))
                .child(
                    IconButton::new(format!("{}-close", self.id), icons::CLOSE)
                        .size(ControlSize::Xs)
                        .icon_size(IconSize::Xs)
                        .tooltip("Cerrar terminal")
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
        });
        let trailing = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(metrics.control_height_xs())
            .child(
                div()
                    .when(close.is_some(), |this| {
                        this.group_hover(group.clone(), |this| this.opacity(0.0))
                    })
                    .child(StatusDot::new(status)),
            )
            .children(close);

        let title_line = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(ui.text)
                    .when(selected, |this| this.font_weight(FontWeight::MEDIUM))
                    .child(self.title.clone()),
            )
            .when(agent.count > 1, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .px(metrics.spacing_xs())
                        .rounded(metrics.radius_full())
                        .bg(ui.text.opacity(0.08))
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
            .child(trailing);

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
            .pl(lane + metrics.spacing_xs())
            .pr(metrics.control_height_xs())
            .text_size(metrics.palette_detail_size())
            .children(attention)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(detail_color)
                    .child(detail_text(&agent)),
            )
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
                .pl(lane + metrics.spacing_xs())
                .pr(metrics.control_height_xs())
                .pt(metrics.spacing_xxs())
                .child(ProgressBar::new(value).tone(status.tone()))
        });

        let bar = selected.then(|| {
            div()
                .absolute()
                .left_0()
                .top(metrics.spacing_sm())
                .bottom(metrics.spacing_sm())
                .w(metrics.selection_bar())
                .rounded(metrics.radius_full())
                .bg(ui.accent)
        });

        let on_click = self.on_click.clone();
        div()
            .id(self.id.clone())
            .group(group)
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(metrics.spacing_xxs())
            .min_h(metrics.agent_row_height())
            .py(metrics.spacing_xs())
            .pl(metrics.spacing_xs() + metrics.list_indent())
            .pr(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(if self.focused {
                ui.focus
            } else {
                transparent_black()
            })
            .text_size(metrics.font_size * 0.875)
            .cursor_pointer()
            .when(selected, |this| this.bg(ui.accent_soft))
            .when(!selected, |this| {
                this.hover(move |this| this.bg(ui.chrome_hover))
                    .active(move |this| this.bg(ui.chrome_active))
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .children(bar)
            .child(title_line)
            .child(detail_line)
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
