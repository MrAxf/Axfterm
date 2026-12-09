//! Marco común de las tarjetas de terminal de la sidebar (shell y agente):
//! fondo, barra de selección, borde de foco, carril de icono y carril final
//! con el estado, que cede el sitio al botón de cierre en hover.
//!
//! Ambas tarjetas tienen la misma altura fija y la misma estructura de tres
//! líneas: identidad (icono, título, estado), qué está pasando, y dónde y
//! cuándo (perfil · cwd a la izquierda, tiempo a la derecha). El progreso,
//! si lo hay, es una barra fina sobre el borde inferior: no ocupa línea.

use std::rc::Rc;

use axf_ui::components::{
    ControlSize, IconButton, IconSize, ProfileIcon, ProfileIconSource, ProgressBar, StatusDot,
    TabStatus, Tone,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, Div, Hsla, InteractiveElement as _, ParentElement as _, Pixels, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, transparent_black,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::UiTokens;
use axf_ui::{brand, icons};

/// Manejador de clic compartido entre la fila y sus botones.
pub(super) type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Estado de interacción de una tarjeta.
pub(super) struct CardChrome {
    pub(super) id: SharedString,
    pub(super) selected: bool,
    pub(super) focused: bool,
    pub(super) on_click: Option<Handler>,
    pub(super) on_close: Option<Handler>,
}

impl CardChrome {
    pub(super) fn new(id: SharedString) -> Self {
        Self {
            id,
            selected: false,
            focused: false,
            on_click: None,
            on_close: None,
        }
    }

    /// Nombre del grupo de hover de la tarjeta.
    pub(super) fn group(&self) -> SharedString {
        SharedString::from(format!("{}-group", self.id))
    }

    /// Contenedor de la tarjeta; las líneas se añaden como hijos.
    pub(super) fn frame(&self, metrics: UiMetrics, ui: UiTokens) -> Stateful<Div> {
        let bar = self.selected.then(|| {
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
            .group(self.group())
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(metrics.spacing_xxs())
            .h(metrics.sidebar_card_height())
            .overflow_hidden()
            .py(metrics.spacing_xs())
            .pl(metrics.spacing_xs() + metrics.list_indent())
            .pr(metrics.spacing_xs())
            .rounded(metrics.item_radius())
            .border_1()
            .border_color(if self.focused {
                ui.focus
            } else {
                transparent_black()
            })
            .text_size(metrics.text_md())
            .cursor_pointer()
            .when(self.selected, |this| this.bg(ui.accent_soft))
            .when(!self.selected, |this| {
                this.hover(move |this| this.bg(ui.ghost_hover))
                    .active(move |this| this.bg(ui.ghost_active))
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .children(bar)
    }

    /// Carril final: estado (si lo hay); en hover lo sustituye el cierre.
    pub(super) fn trailing(&self, status: Option<TabStatus>, metrics: UiMetrics) -> Div {
        let group = self.group();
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
        let has_close = close.is_some();
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(metrics.control_height_xs())
            .children(status.map(|status| {
                div()
                    .when(has_close, |this| {
                        this.group_hover(group.clone(), |this| this.opacity(0.0))
                    })
                    .child(StatusDot::new(status))
            }))
            .children(close)
    }
}

/// Carril fijo del icono de la terminal o del agente.
pub(super) fn icon_lane(icon: &'static str, fallback: Hsla, metrics: UiMetrics) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(metrics.icon_lg())
        .child(
            ProfileIcon::new(ProfileIconSource::Svg(icon))
                .size(IconSize::Md)
                .color(brand::icon_color(icon, fallback)),
        )
}

/// Sangría de las líneas secundarias: alineadas con el título.
pub(super) fn detail_indent(metrics: UiMetrics) -> Pixels {
    metrics.icon_lg() + metrics.spacing_xs()
}

/// Primera línea: icono, título y lo que se añada, con alto fijo.
pub(super) fn title_line(metrics: UiMetrics) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xs())
        .min_w_0()
        .h(metrics.sidebar_card_title_line())
}

/// Línea secundaria con alto fijo, alineada con el título.
pub(super) fn detail_line(metrics: UiMetrics, size: Pixels) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xs())
        .min_w_0()
        .h(metrics.sidebar_card_line())
        .pl(detail_indent(metrics))
        .pr(metrics.spacing_xxs())
        .text_size(size)
}

/// Tercera línea: contexto (perfil · cwd) recortable y, a la derecha, un
/// tiempo que nunca se recorta.
pub(super) fn context_line(
    metrics: UiMetrics,
    ui: UiTokens,
    context: String,
    time: Option<String>,
) -> Div {
    detail_line(metrics, metrics.palette_meta_size())
        .child(ellipsis(ui.subtle, context))
        .children(time.map(|time| div().flex_shrink_0().text_color(ui.subtle).child(time)))
}

/// Barra de progreso fina sobre el borde inferior de la tarjeta.
pub(super) fn progress_strip(value: u8, tone: Tone, metrics: UiMetrics) -> Div {
    div()
        .absolute()
        .bottom(metrics.hairline())
        .left(detail_indent(metrics) + metrics.spacing_xs() + metrics.list_indent())
        .right(metrics.spacing_sm())
        .child(ProgressBar::new(value).tone(tone))
}

/// Texto de una línea que se recorta con elipsis.
pub(super) fn ellipsis(color: Hsla, text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(color)
        .child(text.into())
}
