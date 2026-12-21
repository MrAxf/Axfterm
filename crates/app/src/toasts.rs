//! Pila de avisos flotantes sobre la esquina inferior derecha.
//!
//! Plegada, el aviso más reciente va delante y los demás asoman detrás como
//! una baraja. Con el ratón encima se despliega, con «Ver todo» y
//! «Descartar», y la cuenta atrás se pausa.

use std::time::Instant;

use axf_ui::components::{NoticeIcon, Toast, ToastLife};
use axf_ui::gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, ease_out_quint,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};

use crate::actions::{OpenConfig, ToggleNotifications};
use crate::icon_ids;
use crate::model::{AppModel, LiveNotice, LoggedNotice, Notice, NoticeAction};
use crate::tab_info;

/// Avisos que asoman detrás del primero con la pila plegada.
const PEEKING: usize = 2;

/// Icono de un aviso: el glifo del agente con su estado o el del tono.
pub(crate) fn notice_icon(notice: &Notice) -> NoticeIcon {
    let tone = notice.tone.tone();
    match &notice.agent {
        Some(agent) => NoticeIcon::agent(
            tone,
            icon_ids::agent(&agent.icon),
            tab_info::agent_status(agent.state),
        ),
        None => NoticeIcon::new(tone, notice.icon.unwrap_or_else(|| notice.tone.icon())),
    }
}

/// Ejecuta la acción de un aviso (ir a su pestaña o abrir `config.toml`).
pub(crate) fn activate_notice(
    model: &Entity<AppModel>,
    id: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let action = model.update(cx, |model, cx| model.activate_notice(id, window, cx));
    match action {
        Some(NoticeAction::OpenConfig) => window.dispatch_action(Box::new(OpenConfig), cx),
        None => {}
    }
}

/// Vista de la pila.
pub(crate) struct ToastStack {
    model: Entity<AppModel>,
    hovered: bool,
    _subscription: Subscription,
}

impl std::fmt::Debug for ToastStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToastStack")
            .field("hovered", &self.hovered)
            .finish_non_exhaustive()
    }
}

impl ToastStack {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        let subscription = cx.observe(&model, |_, _, cx| cx.notify());
        Self {
            model,
            hovered: false,
            _subscription: subscription,
        }
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<'_, Self>) {
        self.hovered = hovered;
        self.model
            .update(cx, |model, cx| model.set_notices_paused(hovered, cx));
        cx.notify();
    }

    /// Studio: pila desplegada sin ratón.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_expand(&mut self, cx: &mut Context<'_, Self>) {
        self.set_hovered(true, cx);
    }

    fn render_toast(&self, live: LiveNotice, entry: &LoggedNotice, now: Instant) -> Toast {
        let notice = &entry.notice;
        let id = entry.id;
        let life = live.fraction(now).map(|fraction| ToastLife {
            fraction,
            remaining: live.remaining(now).unwrap_or_default(),
            running: live.running(),
            generation: live.generation,
        });
        let close = self.model.clone();
        let toast = Toast::new(
            id,
            notice.tone.tone(),
            notice_icon(notice),
            notice.text.clone(),
        )
        .count(entry.count)
        .detail(notice.detail.clone())
        .meta(notice.meta.clone())
        .life(life)
        .on_close(move |_, _, cx| {
            close.update(cx, |model, cx| model.dismiss_notice(id, cx));
        });
        match notice.target() {
            Some(label) => {
                let model = self.model.clone();
                toast.action(label, move |_, window, cx| {
                    activate_notice(&model, id, window, cx);
                })
            }
            None => toast,
        }
    }

    /// Cabecera de la pila desplegada.
    fn render_header(&self, count: usize, ui: UiTokens, metrics: UiMetrics) -> AnyElement {
        let pill = move || {
            div()
                .flex()
                .items_center()
                .h(metrics.control_height_xs())
                .px(metrics.spacing_md())
                .rounded(metrics.radius_full())
                .bg(ui.surface_raised)
                .border_1()
                .border_color(ui.border)
                .shadow(metrics.elevation_overlay(ui.shadow))
                .text_size(metrics.text_sm())
                .text_color(ui.muted)
                .whitespace_nowrap()
        };
        let model = self.model.clone();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .child(
                pill()
                    .text_color(ui.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{count} avisos")),
            )
            .child(div().flex_1())
            .child(
                pill()
                    .id("toasts-all")
                    .cursor_pointer()
                    .hover(move |this| this.text_color(ui.text).bg(ui.surface))
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(ToggleNotifications), cx);
                    })
                    .child("Ver todo"),
            )
            .child(
                pill()
                    .id("toasts-clear")
                    .cursor_pointer()
                    .hover(move |this| this.text_color(ui.text).bg(ui.surface))
                    .on_click(move |_, _, cx| {
                        model.update(cx, |model, cx| model.clear_live_notices(cx));
                    })
                    .child("Descartar"),
            )
            .into_any_element()
    }
}

/// Borde de un aviso apilado detrás: asoma por encima del siguiente.
fn peek_card(depth: usize, ui: UiTokens, metrics: UiMetrics) -> AnyElement {
    let inset = metrics.spacing_md() * depth as f32;
    div()
        .mx(inset)
        .h(metrics.toast_peek() + metrics.radius_lg())
        .mb(-metrics.radius_lg())
        .rounded_t(metrics.radius_lg())
        .bg(ui
            .surface_raised
            .blend(ui.background.opacity(0.12 * depth as f32)))
        .border_1()
        .border_color(ui.border)
        .shadow(metrics.elevation_overlay(ui.shadow))
        .into_any_element()
}

impl Render for ToastStack {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let items: Vec<(LiveNotice, LoggedNotice)> = {
            let model = self.model.read(cx);
            model
                .notices
                .iter()
                .filter_map(|live| Some((*live, model.notice_log.get(live.id)?.clone())))
                .collect()
        };
        if items.is_empty() {
            // La pila desaparece bajo el ratón sin que llegue el «fuera».
            self.hovered = false;
            return div().into_any_element();
        }
        let now = Instant::now();
        let expanded = self.hovered && items.len() > 1;
        let container = div()
            .id("toasts")
            .flex()
            .flex_col()
            .w(metrics.toast_width())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.set_hovered(*hovered, cx)));
        if expanded {
            // El más reciente abajo, pegado a la barra de estado.
            let cards: Vec<AnyElement> = items
                .iter()
                .rev()
                .map(|(live, entry)| self.render_toast(*live, entry, now).into_any_element())
                .collect();
            return container
                .gap(metrics.spacing_sm())
                .child(self.render_header(items.len(), ui, metrics))
                .children(cards)
                .into_any_element();
        }
        let (live, entry) = &items[0];
        let behind = (items.len() - 1).min(PEEKING);
        let front = div()
            .child(self.render_toast(*live, entry, now))
            .with_animation(
                ("toast-in", entry.id),
                Animation::new(metrics.motion_base()).with_easing(ease_out_quint()),
                move |this, delta| this.opacity(delta).mt(metrics.spacing_lg() * (1.0 - delta)),
            );
        container
            .children(
                (1..=behind)
                    .rev()
                    .map(|depth| peek_card(depth, ui, metrics)),
            )
            .child(front)
            .into_any_element()
    }
}
