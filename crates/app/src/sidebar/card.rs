//! Marco común de las tarjetas de terminal de la sidebar (shell y agente):
//! fondo, borde de selección y de foco, carril de icono y carril final con el
//! botón de cierre, que solo se ve en hover.
//!
//! Ambas tarjetas tienen la misma altura fija y dos líneas: identidad
//! (icono, título y, en agentes, lo que tocaron) y qué pasa y cuándo (punto
//! bajo el icono, estado y tiempo a la derecha). El resto lo enseña la ficha
//! lateral al pasar el ratón.

use std::rc::Rc;

use axf_ui::components::{
    ControlSize, IconButton, IconSize, ProfileIcon, ProfileIconSource, StatusDot, TabStatus,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    App, ClickEvent, Div, Hsla, InteractiveElement as _, ParentElement as _, SharedString,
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

    /// Contenedor de la tarjeta; las líneas se añaden como hijos. La
    /// seleccionada lleva fondo y borde de acento (la guía del bloque marca
    /// su codo en acento); el foco de teclado, el borde de foco.
    pub(super) fn frame(&self, metrics: UiMetrics, ui: UiTokens) -> Stateful<Div> {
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
            .px(metrics.spacing_xs())
            .rounded(metrics.item_radius())
            .border_1()
            .border_color(if self.focused {
                ui.focus
            } else if self.selected {
                ui.accent_muted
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
    }

    /// Carril final con el cierre, visible solo en hover. El hueco se
    /// reserva siempre para que el título no salte.
    pub(super) fn trailing(&self, metrics: UiMetrics) -> Div {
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
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(metrics.control_height_xs())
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

/// Segunda línea, alineada con el icono: el punto de estado en el mismo
/// carril que él, `label` (estado o mensaje) bajo el título y, a la derecha,
/// un tiempo que nunca se recorta. El resto (perfil, directorio…) va en la
/// ficha lateral ([`super::peek`]).
pub(super) fn meta_line(
    metrics: UiMetrics,
    ui: UiTokens,
    status: TabStatus,
    label: Div,
    time: Option<String>,
) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(metrics.spacing_xs())
        .min_w_0()
        .h(metrics.sidebar_card_line())
        .pr(metrics.spacing_xxs())
        .text_size(metrics.palette_detail_size())
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .w(metrics.icon_lg())
                .child(StatusDot::new(status).plain()),
        )
        .child(label)
        .children(time.map(|time| {
            div()
                .flex_shrink_0()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.subtle)
                .child(time)
        }))
}

/// Etiqueta de estado de la segunda línea: ocupa el hueco y se recorta.
pub(super) fn label(color: Hsla, text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(color)
        .child(text.into())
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
