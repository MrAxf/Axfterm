//! Campos de los editores en tarjeta: etiqueta, caja con halo y ayuda, que
//! deja su sitio al error del campo.

use axf_ui::components::{ControlSize, TextField};
use axf_ui::gpui::component::input::InputState;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Div, Entity, Focusable as _, FontWeight, Hsla, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div,
};
use axf_ui::theme::{self, UiTokens};

use super::draft::form::{FormError, FormField};

/// Mensaje de error de un campo, si es el suyo.
pub(super) fn error_of(error: Option<&FormError>, field: FormField) -> Option<SharedString> {
    error
        .filter(|error| error.field == Some(field))
        .map(|error| error.message.clone().into())
}

/// Fondo opaco de una tarjeta activa: con uno translúcido, el halo (que es
/// una sombra) se vería a través y teñiría todo el interior.
pub(super) fn active_fill(ui: UiTokens) -> Hsla {
    ui.surface_raised.blend(ui.ghost_hover)
}

/// Fondo opaco de un pozo que puede llevar halo.
pub(super) fn well_fill(ui: UiTokens) -> Hsla {
    ui.surface_raised.blend(ui.background.opacity(0.55))
}

/// Borde y halo de una caja de entrada: error, foco o reposo.
pub(super) fn well(base: Div, focused: bool, invalid: bool, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let (border, glow) = if invalid {
        (ui.danger.opacity(0.4), Some(ui.danger.opacity(0.2)))
    } else if focused {
        (ui.accent_muted, Some(ui.glow))
    } else {
        (ui.border, None)
    };
    base.rounded(metrics.radius_md())
        .bg(well_fill(ui))
        .border_1()
        .border_color(border)
        .when_some(glow, |this, glow| {
            this.shadow(vec![metrics.focus_glow(glow)])
        })
}

/// Caja de texto de una línea.
pub(super) fn input(
    state: &Entity<InputState>,
    label: &'static str,
    mono: bool,
    invalid: bool,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    well(div(), focused, invalid, cx)
        .flex_1()
        .min_w_0()
        .px(metrics.spacing_xs())
        .when(mono, |this| {
            this.font_family(theme::state(cx).fonts.mono.clone())
        })
        .child(
            TextField::new(state.clone())
                .size(ControlSize::Sm)
                .borderless()
                .aria_label(label)
                .full_width(),
        )
        .into_any_element()
}

/// Etiqueta, control y ayuda (o el error).
pub(super) fn labelled(
    label: &'static str,
    control: AnyElement,
    help: Option<&'static str>,
    error: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let color = if error.is_some() {
        ui.danger
    } else {
        ui.subtle
    };
    let note = error.or_else(|| help.map(SharedString::from));
    div()
        .flex()
        .flex_col()
        .gap(metrics.spacing_xs())
        .child(
            div()
                .text_size(metrics.text_sm())
                .font_weight(FontWeight::MEDIUM)
                .text_color(ui.muted)
                .child(label),
        )
        .child(control)
        .when_some(note, |this, note| {
            this.child(
                div()
                    .text_size(metrics.text_xs())
                    .text_color(color)
                    .child(note),
            )
        })
        .into_any_element()
}
