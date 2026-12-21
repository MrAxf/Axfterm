//! Popover de notificaciones: historial de los avisos de la app y de los
//! agentes, el más reciente primero, con filtros y grupos («Sin leer»,
//! «Últimas 24 h», «Antes»). Se abre desde la campana de la barra de estado o
//! con `notifications.toggle`; lo no leído se marca al cerrarlo, no al
//! abrirlo, para que se vea qué es nuevo. Clic o Enter ejecuta la acción del
//! aviso (ir a su pestaña, abrir `config.toml`).

use std::time::{Duration, SystemTime};

use axf_ui::components::toast::body as notice_body;
use axf_ui::components::{Button, ControlSize, EmptyState, Icon, IconButton, IconSize, Kbd};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use axf_ui::{icons, theme};

use crate::actions::{NOTIFICATIONS_CONTEXT, notifications as nav};
use crate::model::{AppModel, LoggedNotice, NoticeTone};
use crate::sidebar::detail::format_ago;
use crate::toasts::{activate_notice, notice_icon};

/// Grupo de hover de una fila: sus acciones aparecen al pasar el ratón.
const ROW_GROUP: &str = "notice-row";
/// Ventana del grupo «Últimas 24 h».
const RECENT: Duration = Duration::from_secs(24 * 60 * 60);

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationsEvent {
    /// Cerrar el popover.
    Dismiss,
}

/// Filtro de la lista.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Agents,
    Errors,
}

impl Filter {
    const ALL: [Self; 3] = [Self::All, Self::Agents, Self::Errors];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Agents => "Agentes",
            Self::Errors => "Errores",
        }
    }

    fn accepts(self, entry: &LoggedNotice) -> bool {
        match self {
            Self::All => true,
            Self::Agents => entry.notice.agent.is_some(),
            Self::Errors => entry.notice.tone == NoticeTone::Error,
        }
    }

    fn step(self, delta: isize) -> Self {
        let index = Self::ALL.iter().position(|f| *f == self).unwrap_or(0) as isize;
        let len = Self::ALL.len() as isize;
        Self::ALL[(index + delta).rem_euclid(len) as usize]
    }
}

/// Grupo de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Unread,
    Recent,
    Older,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Self::Unread => "SIN LEER",
            Self::Recent => "ÚLTIMAS 24 H",
            Self::Older => "ANTES",
        }
    }

    fn of(entry: &LoggedNotice, now: SystemTime) -> Self {
        if !entry.read {
            return Self::Unread;
        }
        match now.duration_since(entry.at) {
            Ok(age) if age >= RECENT => Self::Older,
            _ => Self::Recent,
        }
    }
}

/// Filas visibles con un filtro, en orden de grupo y, dentro, del historial.
fn visible(
    entries: impl Iterator<Item = LoggedNotice>,
    filter: Filter,
    now: SystemTime,
) -> Vec<(Group, LoggedNotice)> {
    let mut rows: Vec<(Group, LoggedNotice)> = entries
        .filter(|entry| filter.accepts(entry))
        .map(|entry| (Group::of(&entry, now), entry))
        .collect();
    // Estable: conserva el orden del historial dentro de cada grupo.
    rows.sort_by_key(|(group, _)| *group);
    rows
}

/// Vista del popover.
pub(crate) struct NotificationsView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    filter: Filter,
    cursor: usize,
    confirm_clear: bool,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl std::fmt::Debug for NotificationsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationsView")
            .field("filter", &self.filter)
            .field("cursor", &self.cursor)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<NotificationsEvent> for NotificationsView {}

impl Focusable for NotificationsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl NotificationsView {
    pub(crate) fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let subscription = cx.observe(&model, |this, _, cx| {
            this.clamp_cursor(cx);
            cx.notify();
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            model,
            focus,
            filter: Filter::All,
            cursor: 0,
            confirm_clear: false,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }
    }

    fn rows(&self, cx: &App) -> Vec<(Group, LoggedNotice)> {
        let log = &self.model.read(cx).notice_log;
        visible(log.entries().cloned(), self.filter, SystemTime::now())
    }

    fn clamp_cursor(&mut self, cx: &App) {
        let len = self.rows(cx).len();
        self.cursor = self.cursor.min(len.saturating_sub(1));
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let rows = self.rows(cx);
        if rows.is_empty() {
            return;
        }
        let len = rows.len() as isize;
        self.cursor = (self.cursor as isize + delta).rem_euclid(len) as usize;
        // Cada grupo añade su cabecera como hijo de la lista.
        let headers = rows
            .iter()
            .take(self.cursor + 1)
            .map(|(group, _)| *group)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        self.scroll.scroll_to_item(self.cursor + headers);
        cx.notify();
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<'_, Self>) {
        self.filter = filter;
        self.cursor = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn activate(&mut self, id: u64, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.emit(NotificationsEvent::Dismiss);
        activate_notice(&self.model, id, window, cx);
    }

    fn activate_selected(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm_clear {
            self.clear(cx);
            return;
        }
        if let Some((_, entry)) = self.rows(cx).get(self.cursor) {
            self.activate(entry.id, window, cx);
        }
    }

    fn remove(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.remove_notice(id, cx));
    }

    fn remove_selected(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((_, entry)) = self.rows(cx).get(self.cursor) {
            self.remove(entry.id, cx);
        }
    }

    fn clear(&mut self, cx: &mut Context<'_, Self>) {
        self.confirm_clear = false;
        self.cursor = 0;
        self.model
            .update(cx, |model, cx| model.clear_notice_log(cx));
    }

    fn cancel(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm_clear {
            self.confirm_clear = false;
            cx.notify();
        } else {
            cx.emit(NotificationsEvent::Dismiss);
        }
    }

    fn render_header(&self, unread: usize, empty: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let model = self.model.clone();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .pl(metrics.spacing_lg())
            .pr(metrics.spacing_sm())
            .pt(metrics.spacing_md())
            .pb(metrics.spacing_sm())
            .child(
                div()
                    .text_size(metrics.text_md())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.text)
                    .child("Notificaciones"),
            )
            .when(unread > 0, |this| {
                this.child(
                    div()
                        .px(metrics.spacing_sm())
                        .rounded(metrics.radius_full())
                        .bg(ui.accent_soft)
                        .text_color(ui.accent)
                        .text_size(metrics.text_xs())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{unread} sin leer")),
                )
            })
            .child(div().flex_1())
            .child(
                IconButton::new("notifications-read", icons::CHECK)
                    .size(ControlSize::Xs)
                    .tooltip("Marcar todo como leído")
                    .disabled(unread == 0)
                    .on_click(move |_, _, cx| {
                        model.update(cx, |model, cx| model.mark_notices_read(cx));
                    }),
            )
            .child(
                IconButton::new("notifications-clear", icons::TRASH)
                    .size(ControlSize::Xs)
                    .tooltip("Limpiar el historial")
                    .disabled(empty)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_clear = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_filters(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let log = &self.model.read(cx).notice_log;
        let counts: Vec<usize> = Filter::ALL
            .iter()
            .map(|filter| log.entries().filter(|entry| filter.accepts(entry)).count())
            .collect();
        div()
            .flex()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_md())
            .pb(metrics.spacing_sm())
            .children(Filter::ALL.iter().zip(counts).map(|(filter, count)| {
                let filter = *filter;
                let selected = self.filter == filter;
                div()
                    .id(filter.label())
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .h(metrics.control_height_xs())
                    .px(metrics.spacing_md())
                    .rounded(metrics.radius_full())
                    .border_1()
                    .text_size(metrics.text_sm())
                    .cursor_pointer()
                    .map(|this| {
                        if selected {
                            this.bg(ui.accent_soft)
                                .border_color(ui.accent_muted)
                                .text_color(ui.text)
                                .font_weight(FontWeight::SEMIBOLD)
                        } else {
                            this.border_color(ui.surface_raised.opacity(0.0))
                                .text_color(ui.muted)
                                .hover(move |this| this.bg(ui.ghost_hover).text_color(ui.text))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
                    .child(filter.label())
                    .child(
                        div()
                            .text_size(metrics.text_xs())
                            .text_color(ui.subtle)
                            .font_weight(FontWeight::NORMAL)
                            .child(count.to_string()),
                    )
            }))
            .into_any_element()
    }

    fn render_confirm(&self, count: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .mx(metrics.spacing_sm())
            .mb(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .pl(metrics.spacing_md())
            .pr(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .bg(ui.danger_soft)
            .text_size(metrics.text_sm())
            .child(
                div()
                    .flex_1()
                    .child(format!("¿Vaciar el historial ({count})?")),
            )
            .child(
                Button::new("notifications-clear-no", "Cancelar")
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_clear = false;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("notifications-clear-yes", "Limpiar")
                    .danger()
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| this.clear(cx))),
            )
            .into_any_element()
    }

    fn render_row(
        &self,
        index: usize,
        entry: &LoggedNotice,
        now: SystemTime,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let notice = &entry.notice;
        let id = entry.id;
        let selected = index == self.cursor;
        let pending = self.model.read(cx).notice_pending(notice);
        let target = notice.target().is_some();
        let ago = now
            .duration_since(entry.at)
            .map(format_ago)
            .unwrap_or_else(|_| "ahora".to_owned());
        let (rest, hover) = if pending {
            (ui.warning_soft, ui.warning_soft.opacity(1.5))
        } else {
            (ui.surface_raised.opacity(0.0), ui.ghost_hover)
        };
        let status = if pending {
            div()
                .text_size(metrics.text_xs())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.warning)
                .child("esperando")
        } else {
            div()
                .text_size(metrics.text_xs())
                .text_color(ui.subtle)
                .child(ago)
        };
        let actions = div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .child(
                IconButton::new(format!("notification-x-{id}"), icons::CLOSE)
                    .size(ControlSize::Xs)
                    .aria_label("Descartar")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove(id, cx);
                    })),
            )
            .when(target, |this| {
                this.child(
                    Icon::new(icons::CHEVRON_RIGHT)
                        .size(IconSize::Sm)
                        .color(ui.muted),
                )
            });
        div()
            .id(("notification", id as usize))
            .group(ROW_GROUP)
            .relative()
            .flex()
            .items_start()
            .gap(metrics.spacing_md())
            .pl(metrics.spacing_md())
            .pr(metrics.spacing_sm())
            .py(metrics.spacing_sm())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(if selected {
                ui.divider
            } else {
                rest.opacity(0.0)
            })
            .bg(if selected { hover } else { rest })
            .hover(move |this| this.bg(hover))
            .when(target, |this| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate(id, window, cx);
                    }))
            })
            .when(!entry.read, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(metrics.spacing_xxs() * 1.5)
                        .top(metrics.spacing_sm() + metrics.notice_icon(true) / 2.0 - px(3.0))
                        .size(px(6.0))
                        .rounded(metrics.radius_full())
                        .bg(ui.accent),
                )
            })
            .child(notice_icon(notice).compact())
            .child(notice_body(
                &notice.text.clone().into(),
                entry.count,
                notice.detail.clone().map(Into::into),
                notice.meta.clone().map(Into::into),
                ui,
                metrics,
            ))
            .child(
                div()
                    .relative()
                    .flex()
                    .justify_end()
                    .flex_shrink_0()
                    .min_w(metrics.control_height_xs() * 2.6)
                    .pt(metrics.spacing_xxs())
                    .child(
                        status
                            .when(selected, |this| this.opacity(0.0))
                            .group_hover(ROW_GROUP, |style| style.opacity(0.0)),
                    )
                    .child(
                        actions
                            .opacity(if selected { 1.0 } else { 0.0 })
                            .group_hover(ROW_GROUP, |style| style.opacity(1.0)),
                    ),
            )
            .into_any_element()
    }

    fn render_list(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rows = self.rows(cx);
        let empty_log = self.model.read(cx).notice_log.is_empty();
        if rows.is_empty() {
            let (title, text) = match (empty_log, self.filter) {
                (true, _) | (false, Filter::All) => (
                    "Sin notificaciones",
                    "Aquí quedan los avisos de la app y de los agentes.",
                ),
                (false, Filter::Agents) => ("Sin avisos de agentes", "Prueba con «Todas»."),
                (false, Filter::Errors) => ("Sin errores", "Prueba con «Todas»."),
            };
            return div()
                .p(metrics.spacing_lg())
                .border_t_1()
                .border_color(ui.divider)
                .child(EmptyState::new(icons::BELL_OFF, title, text).compact())
                .into_any_element();
        }
        let now = SystemTime::now();
        let mut children = Vec::with_capacity(rows.len() + 3);
        let mut current = None;
        for (index, (group, entry)) in rows.iter().enumerate() {
            if current != Some(*group) {
                current = Some(*group);
                children.push(
                    div()
                        .px(metrics.spacing_sm())
                        .pt(metrics.spacing_md())
                        .pb(metrics.spacing_xs())
                        .text_size(metrics.text_xs())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui.subtle)
                        .child(group.label())
                        .into_any_element(),
                );
            }
            children.push(self.render_row(index, entry, now, cx));
        }
        div()
            .id("notifications-list")
            .flex()
            .flex_col()
            .gap(metrics.hairline())
            .px(metrics.spacing_sm())
            .pb(metrics.spacing_sm())
            .border_t_1()
            .border_color(ui.divider)
            .max_h(metrics.notifications_max_height(window.viewport_size().height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(children)
            .into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let hint = |keys: &[&'static str], label: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xxs())
                .children(keys.iter().map(|key| Kbd::new(*key)))
                .child(div().pl(metrics.spacing_xxs()).child(label))
        };
        div()
            .flex()
            .flex_wrap()
            .gap(metrics.spacing_md())
            .px(metrics.spacing_lg())
            .py(metrics.spacing_sm())
            .border_t_1()
            .border_color(ui.divider)
            .text_size(metrics.text_xs())
            .text_color(ui.subtle)
            .child(hint(&["↑", "↓"], "elegir"))
            .child(hint(&["Enter"], "ir"))
            .child(hint(&["Supr"], "descartar"))
            .child(hint(&["←", "→"], "filtro"))
            .into_any_element()
    }
}

impl Render for NotificationsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (unread, total) = {
            let log = &self.model.read(cx).notice_log;
            (log.unread(), log.len())
        };
        div()
            .id("notifications")
            .key_context(NOTIFICATIONS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Cancel, _, cx| this.cancel(cx)))
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)))
            .on_action(
                cx.listener(|this, _: &nav::Activate, window, cx| {
                    this.activate_selected(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &nav::Dismiss, _, cx| this.remove_selected(cx)))
            .on_action(cx.listener(|this, _: &nav::NextFilter, _, cx| {
                this.set_filter(this.filter.step(1), cx)
            }))
            .on_action(cx.listener(|this, _: &nav::PreviousFilter, _, cx| {
                this.set_filter(this.filter.step(-1), cx)
            }))
            .flex()
            .flex_col()
            .w(metrics.notifications_width())
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(ui.border)
            .bg(ui.surface_raised)
            .shadow(metrics.elevation_overlay(ui.shadow))
            .overflow_hidden()
            .child(self.render_header(unread, total == 0, cx))
            .when(total > 0, |this| this.child(self.render_filters(cx)))
            .when(self.confirm_clear, |this| {
                this.child(self.render_confirm(total, cx))
            })
            .child(self.render_list(window, cx))
            .when(total > 0, |this| this.child(self.render_footer(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Notice, NoticeLog};

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn rows_group_unread_first_and_filter() {
        let mut log = NoticeLog::default();
        log.push(Notice::new(NoticeTone::Error, "viejo"), at(0));
        log.push(Notice::new(NoticeTone::Info, "reciente"), at(90_000));
        log.mark_read();
        log.push(Notice::new(NoticeTone::Error, "nuevo"), at(100_000));
        let now = at(100_010);
        let rows = visible(log.entries().cloned(), Filter::All, now);
        let order: Vec<(Group, &str)> = rows
            .iter()
            .map(|(group, entry)| (*group, entry.notice.text.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![
                (Group::Unread, "nuevo"),
                (Group::Recent, "reciente"),
                (Group::Older, "viejo"),
            ]
        );
        let errors = visible(log.entries().cloned(), Filter::Errors, now);
        assert_eq!(errors.len(), 2);
        assert!(visible(log.entries().cloned(), Filter::Agents, now).is_empty());
    }

    #[test]
    fn filters_cycle_both_ways() {
        assert_eq!(Filter::All.step(1), Filter::Agents);
        assert_eq!(Filter::All.step(-1), Filter::Errors);
        assert_eq!(Filter::Errors.step(1), Filter::All);
    }
}
