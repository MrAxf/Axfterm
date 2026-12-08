//! Tarjeta de una terminal sin agente, en las tres líneas fijas de
//! [`super::card`]: icono, título y estado; estado del proceso (en espera,
//! con actividad, terminado, código de salida); perfil · cwd con la última
//! actividad.

use axf_ui::components::TabStatus;
use axf_ui::gpui;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window,
};
use axf_ui::theme;

use std::rc::Rc;

use super::card::{CardChrome, context_line, detail_line, ellipsis, icon_lane, title_line};
use super::detail::{DetailTone, activity_ago, activity_text};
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

        let title = title_line(metrics)
            .child(icon_lane(self.icon, icon_fallback, metrics))
            .child(
                ellipsis(if exited { ui.muted } else { ui.text }, entry.title.clone())
                    .when(selected, |this| this.font_weight(FontWeight::MEDIUM)),
            )
            .child(self.chrome.trailing(tab_info::status(&entry), metrics));

        let (text, tone) = activity_text(&entry.activity);
        let color = match tone {
            DetailTone::Subtle => ui.subtle,
            DetailTone::Muted | DetailTone::Active => ui.muted,
            DetailTone::Error => TabStatus::Error.color(ui),
        };
        let detail = detail_line(metrics, metrics.palette_detail_size()).child(
            ellipsis(color, text).when(tone == DetailTone::Error, |this| {
                this.font_weight(FontWeight::MEDIUM)
            }),
        );
        let context = context_line(metrics, ui, entry.context(), activity_ago(&entry.activity));

        self.chrome
            .frame(metrics, ui)
            .child(title)
            .child(detail)
            .child(context)
    }
}
