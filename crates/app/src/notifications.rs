//! Popover de notificaciones: historial de los avisos de la app (los mismos
//! que aparecen como toasts), el más reciente primero. Se abre desde la
//! campana de la barra de estado o con `notifications.toggle`; al abrirse
//! marca todo como leído. Clic en un aviso con pestaña lleva a ella.

use std::time::SystemTime;

use axf_ui::components::{Button, EmptyState, Icon, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use crate::actions::{NOTIFICATIONS_CONTEXT, palette as nav};
use crate::model::{AppModel, LoggedNotice};
use crate::sidebar::detail::format_ago;

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationsEvent {
    /// Cerrar el popover.
    Dismiss,
}

/// Vista del popover.
pub(crate) struct NotificationsView {
    model: Entity<AppModel>,
    focus: FocusHandle,
}

impl std::fmt::Debug for NotificationsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationsView").finish_non_exhaustive()
    }
}

impl EventEmitter<NotificationsEvent> for NotificationsView {}

impl Focusable for NotificationsView {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl NotificationsView {
    pub(crate) fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        model.update(cx, |model, cx| model.mark_notices_read(cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self { model, focus }
    }

    fn render_entry(
        &self,
        index: usize,
        entry: &LoggedNotice,
        now: SystemTime,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let notice = &entry.notice;
        let (icon, color) = if notice.error {
            (icons::ALERT_CIRCLE, ui.danger)
        } else {
            (icons::INFO_CIRCLE, ui.info)
        };
        let ago = now
            .duration_since(entry.at)
            .map(format_ago)
            .unwrap_or_else(|_| "ahora".to_owned());
        let tab = notice.tab;
        div()
            .id(("notification", index))
            .flex()
            .items_start()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .when(tab.is_some(), |this| {
                this.cursor_pointer()
                    .hover(move |this| this.bg(ui.surface_hover))
            })
            .when_some(tab, |this, tab| {
                this.on_click(cx.listener(move |this, _, window, cx| {
                    this.model
                        .update(cx, |model, cx| model.activate_tab(tab, window, cx));
                    cx.emit(NotificationsEvent::Dismiss);
                }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(metrics.line_height)
                    .child(Icon::new(icon).size(IconSize::Sm).color(color)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(metrics.spacing_xxs())
                    .child(
                        div()
                            .text_size(metrics.text_md())
                            .text_color(ui.text)
                            .child(notice.text.clone()),
                    )
                    .when_some(notice.detail.clone(), |this, detail| {
                        this.child(
                            div()
                                .text_size(metrics.text_sm())
                                .text_color(ui.muted)
                                .child(detail),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h(metrics.line_height)
                    .text_size(metrics.text_xs())
                    .text_color(ui.subtle)
                    .child(ago),
            )
            .into_any_element()
    }
}

impl Render for NotificationsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let log = self.model.read(cx).notice_log.clone();
        let now = SystemTime::now();
        let empty = log.is_empty();
        let entries: Vec<AnyElement> = log
            .entries()
            .enumerate()
            .map(|(index, entry)| self.render_entry(index, entry, now, cx))
            .collect();

        let clear = (!empty).then(|| {
            let model = self.model.clone();
            Button::new("notifications-clear", "Limpiar")
                .ghost()
                .xsmall()
                .icon(icons::TRASH)
                .on_click(move |_, _, cx| {
                    model.update(cx, |model, cx| model.clear_notice_log(cx));
                })
        });
        let header = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm())
            .border_b_1()
            .border_color(ui.divider)
            .child(
                div()
                    .flex_1()
                    .text_size(metrics.text_md())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.text)
                    .child("Notificaciones"),
            )
            .children(clear);

        let body = if empty {
            div()
                .p(metrics.spacing_lg())
                .child(
                    EmptyState::new(
                        icons::BELL_OFF,
                        "Sin notificaciones",
                        "Aquí quedan los avisos de la app y de los agentes.",
                    )
                    .compact(),
                )
                .into_any_element()
        } else {
            div()
                .id("notifications-list")
                .flex()
                .flex_col()
                .gap(metrics.hairline())
                .p(metrics.spacing_xs())
                .max_h(metrics.notifications_max_height(window.viewport_size().height))
                .overflow_y_scroll()
                .children(entries)
                .into_any_element()
        };

        div()
            .id("notifications")
            .key_context(NOTIFICATIONS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(NotificationsEvent::Dismiss)),
            )
            .flex()
            .flex_col()
            .w(metrics.notifications_width())
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(ui.border)
            .bg(ui.surface_raised)
            .shadow(metrics.elevation_overlay(ui.shadow))
            .overflow_hidden()
            .child(header)
            .child(body)
    }
}
