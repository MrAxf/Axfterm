//! Tarjeta de una terminal sin agente: título con su estado y una segunda
//! línea con perfil, directorio actual y actividad (o estado de salida).

use axf_ui::components::TabStatus;
use axf_ui::gpui;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};
use axf_ui::theme;

use std::rc::Rc;

use super::card::{CardChrome, detail_indent, ellipsis, icon_lane};
use super::detail::{DetailTone, activity_text};
use super::rows::TabEntry;
use crate::tab_info;

/// Tarjeta de shell en la sidebar.
#[derive(IntoElement)]
pub(crate) struct ShellCard {
    chrome: CardChrome,
    icon: &'static str,
    entry: TabEntry,
}

impl ShellCard {
    pub(crate) fn new(id: impl Into<SharedString>, icon: &'static str, entry: TabEntry) -> Self {
        Self {
            chrome: CardChrome::new(id.into()),
            icon,
            entry,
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

impl RenderOnce for ShellCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let entry = self.entry;
        let exited = entry.exited();
        let selected = self.chrome.selected;
        let icon_fallback = if selected { ui.text } else { ui.muted };

        let title_line = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .child(icon_lane(self.icon, icon_fallback, metrics))
            .child(
                ellipsis(if exited { ui.muted } else { ui.text }, entry.title.clone())
                    .when(selected, |this| this.font_weight(FontWeight::MEDIUM)),
            )
            .child(self.chrome.trailing(tab_info::status(&entry), metrics));

        let activity = activity_text(&entry.activity).map(|(text, tone)| {
            let color = match tone {
                DetailTone::Subtle => ui.subtle,
                DetailTone::Muted => ui.muted,
                DetailTone::Error => TabStatus::Error.color(ui),
            };
            div()
                .flex_shrink_0()
                .text_color(color)
                .when(tone == DetailTone::Error, |this| {
                    this.font_weight(FontWeight::MEDIUM)
                })
                .child(text)
        });
        let detail_line = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .pl(detail_indent(metrics))
            .pr(metrics.control_height_xs())
            .text_size(metrics.palette_detail_size())
            .child(ellipsis(ui.subtle, entry.context(None).unwrap_or_default()))
            .children(activity);

        self.chrome
            .frame(metrics, ui)
            .child(title_line)
            .child(detail_line)
    }
}
