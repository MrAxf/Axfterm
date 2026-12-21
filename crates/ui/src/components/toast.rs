//! Aviso flotante ([`Toast`]) y su icono tintado ([`NoticeIcon`]), que
//! comparte con las filas del historial de notificaciones.

use std::rc::Rc;
use std::time::Duration;

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, relative,
};
use crate::theme::{self, UiTokens};

use super::icon::{Icon, IconSize, ProfileIcon, ProfileIconSource};
use super::icon_button::IconButton;
use super::status::{StatusDot, TabStatus};
use super::{ClickHandler, ControlSize, Tone};

/// Grupo de hover de la tarjeta: la ✕ aparece al pasar el ratón.
const TOAST_GROUP: &str = "toast";

/// Fondo translúcido de un tono (píldora del icono, botón de acción).
pub fn tone_soft(tone: Tone, ui: UiTokens) -> Hsla {
    match tone {
        Tone::Warning => ui.warning_soft,
        Tone::Danger => ui.danger_soft,
        Tone::Neutral => ui.ghost_hover,
        tone => tone.color(ui).opacity(0.14),
    }
}

/// Icono de un aviso: glifo en una píldora tintada con el tono y, si el aviso
/// es de un agente, su punto de estado en la esquina.
#[derive(IntoElement, Clone, Copy, Debug)]
pub struct NoticeIcon {
    tone: Tone,
    icon: &'static str,
    brand: bool,
    status: Option<TabStatus>,
    compact: bool,
}

impl NoticeIcon {
    /// Icono del tono.
    pub fn new(tone: Tone, icon: &'static str) -> Self {
        Self {
            tone,
            icon,
            brand: false,
            status: None,
            compact: false,
        }
    }

    /// Glifo de marca (agente) con sus colores y punto de estado.
    pub fn agent(tone: Tone, icon: &'static str, status: TabStatus) -> Self {
        Self {
            tone,
            icon,
            brand: true,
            status: Some(status),
            compact: false,
        }
    }

    /// Tamaño de fila del historial.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
}

impl RenderOnce for NoticeIcon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let size = if self.compact {
            IconSize::Sm
        } else {
            IconSize::Md
        };
        let glyph = if self.brand {
            ProfileIcon::new(ProfileIconSource::Svg(self.icon))
                .size(size)
                .color(crate::brand::icon_color(self.icon, ui.muted))
                .into_any_element()
        } else {
            Icon::new(self.icon)
                .size(size)
                .color(self.tone.color(ui))
                .into_any_element()
        };
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(metrics.notice_icon(self.compact))
            .rounded(metrics.radius_md())
            .bg(tone_soft(self.tone, ui))
            .child(glyph)
            .when_some(self.status, |this, status| {
                let (lane, _) = metrics.status_dot_lane();
                this.child(
                    div()
                        .absolute()
                        .right(-lane * 0.3)
                        .bottom(-lane * 0.3)
                        .rounded(metrics.radius_full())
                        .bg(ui.surface_raised)
                        .child(StatusDot::new(status).plain()),
                )
            })
    }
}

/// Barra de vida de un aviso que caduca solo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToastLife {
    /// Fracción que queda (1 = recién llegado).
    pub fraction: f32,
    /// Tiempo que queda.
    pub remaining: Duration,
    /// `false` mientras la cuenta está en pausa (ratón encima).
    pub running: bool,
    /// Cambia cada vez que la cuenta se reanuda: reinicia la animación.
    pub generation: u64,
}

/// Aviso flotante de ancho fijo: icono tintado, título (con ×N si se
/// repite), detalle, origen, acción y cierre.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct Toast {
    id: u64,
    tone: Tone,
    icon: NoticeIcon,
    title: SharedString,
    count: usize,
    detail: Option<SharedString>,
    meta: Option<SharedString>,
    action: Option<SharedString>,
    on_action: Option<ClickHandler>,
    on_close: Option<ClickHandler>,
    life: Option<ToastLife>,
}

impl Toast {
    /// Crea un aviso.
    pub fn new(id: u64, tone: Tone, icon: NoticeIcon, title: impl Into<SharedString>) -> Self {
        Self {
            id,
            tone,
            icon,
            title: title.into(),
            count: 1,
            detail: None,
            meta: None,
            action: None,
            on_action: None,
            on_close: None,
            life: None,
        }
    }

    /// Veces que se ha repetido.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// Detalle (hasta dos líneas).
    pub fn detail(mut self, detail: Option<impl Into<SharedString>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Origen: proyecto · pestaña.
    pub fn meta(mut self, meta: Option<impl Into<SharedString>>) -> Self {
        self.meta = meta.map(Into::into);
        self
    }

    /// Acción principal («Ir», «Abrir»…): botón visible y clic en la tarjeta.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(label.into());
        self.on_action = Some(Rc::new(handler));
        self
    }

    /// Cierre con la ✕.
    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// Barra de vida.
    pub fn life(mut self, life: Option<ToastLife>) -> Self {
        self.life = life;
        self
    }
}

impl RenderOnce for Toast {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let color = self.tone.color(ui);
        let (border, halo) = match self.tone {
            Tone::Warning => (color.opacity(0.45), true),
            Tone::Danger => (color.opacity(0.42), false),
            _ => (ui.border, false),
        };
        let mut shadows = metrics.elevation_overlay(ui.shadow);
        if halo {
            shadows.push(metrics.focus_glow(color.opacity(0.14)));
        }
        let card = div()
            .id(ElementId::NamedInteger("toast".into(), self.id))
            .group(TOAST_GROUP)
            .relative()
            .w(metrics.toast_width())
            .overflow_hidden()
            .bg(ui.surface_raised)
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(border)
            .shadow(shadows)
            .text_color(ui.text);
        let on_action = self.on_action.clone();
        card.when_some(on_action, |this, handler| {
            this.cursor_pointer()
                .on_click(move |event, window, cx| handler(event, window, cx))
        })
        .child(
            div()
                .flex()
                .items_start()
                .gap(metrics.spacing_md())
                .p(metrics.spacing_md())
                .child(self.icon)
                .child(body(
                    &self.title,
                    self.count,
                    self.detail,
                    self.meta,
                    ui,
                    metrics,
                ))
                .child(actions(
                    self.id,
                    self.tone,
                    self.action,
                    self.on_action,
                    self.on_close,
                    ui,
                    metrics,
                )),
        )
        .when_some(self.life, |this, life| {
            this.child(life_bar(self.id, life, color, metrics))
        })
        .into_any_element()
    }
}

/// Título con su contador, detalle y origen. Compartido con el historial.
pub fn body(
    title: &SharedString,
    count: usize,
    detail: Option<SharedString>,
    meta: Option<SharedString>,
    ui: UiTokens,
    metrics: crate::metrics::UiMetrics,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(metrics.spacing_xxs())
        .child(
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .min_w_0()
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(title.clone()),
                )
                .when(count > 1, |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .px(metrics.spacing_xs())
                            .rounded(metrics.radius_full())
                            .bg(ui.ghost_hover)
                            .text_size(metrics.text_xs())
                            .text_color(ui.muted)
                            .child(format!("×{count}")),
                    )
                }),
        )
        .when_some(detail, |this, detail| {
            this.child(
                div()
                    .text_size(metrics.text_sm())
                    .text_color(ui.muted)
                    .line_clamp(2)
                    .child(detail),
            )
        })
        .when_some(meta, |this, meta| {
            this.child(
                div()
                    .text_size(metrics.text_xs())
                    .text_color(ui.subtle)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(meta),
            )
        })
        .into_any_element()
}

fn actions(
    id: u64,
    tone: Tone,
    action: Option<SharedString>,
    on_action: Option<ClickHandler>,
    on_close: Option<ClickHandler>,
    ui: UiTokens,
    metrics: crate::metrics::UiMetrics,
) -> AnyElement {
    let (fill, text) = match tone {
        Tone::Warning => (ui.warning_soft, ui.warning),
        _ => (ui.ghost_active, ui.text),
    };
    div()
        .flex()
        .items_center()
        .self_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xxs())
        .when_some(action.zip(on_action), |this, (label, handler)| {
            this.child(
                div()
                    .id(ElementId::NamedInteger("toast-action".into(), id))
                    .flex()
                    .items_center()
                    .h(metrics.control_height_xs())
                    .px(metrics.spacing_sm())
                    .rounded(metrics.radius_md())
                    .bg(fill)
                    .text_color(text)
                    .text_size(metrics.text_sm())
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(move |this| this.bg(fill.blend(ui.text.opacity(0.08))))
                    .on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx);
                    })
                    .child(label),
            )
        })
        .when_some(on_close, |this, handler| {
            this.child(
                div()
                    .opacity(0.0)
                    .group_hover(TOAST_GROUP, |style| style.opacity(1.0))
                    .child(
                        IconButton::new(
                            SharedString::from(format!("toast-close-{id}")),
                            crate::icons::CLOSE,
                        )
                        .size(ControlSize::Xs)
                        .aria_label("Descartar")
                        .on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        }),
                    ),
            )
        })
        .into_any_element()
}

fn life_bar(
    id: u64,
    life: ToastLife,
    color: Hsla,
    metrics: crate::metrics::UiMetrics,
) -> AnyElement {
    let start = life.fraction.clamp(0.0, 1.0);
    let fill = move |fraction: f32, alpha: f32| {
        div()
            .h_full()
            .w(relative(fraction))
            .rounded(metrics.radius_full())
            .bg(color.opacity(alpha))
    };
    let track = div()
        .absolute()
        .bottom_0()
        .left(metrics.spacing_md())
        .right(metrics.spacing_md())
        .h(metrics.toast_life());
    if !life.running || life.remaining.is_zero() {
        // En pausa: la barra se queda donde iba, atenuada.
        return track.child(fill(start, 0.25)).into_any_element();
    }
    track
        .with_animation(
            ElementId::NamedInteger(format!("toast-life-{id}").into(), life.generation),
            Animation::new(life.remaining),
            move |track, delta| track.child(fill(start * (1.0 - delta), 0.6)),
        )
        .into_any_element()
}
