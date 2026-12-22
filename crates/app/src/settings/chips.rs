//! Lista de patrones en chips con un campo al final: Enter o coma añaden y
//! Retroceso, con el campo vacío, quita el último.

use axf_ui::components::{ControlSize, IconButton, TextField};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{
    AnyElement, App, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, SharedString, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::draft::form::parse_patterns;
use super::fields::well;

/// `true` si el evento da por terminado el patrón que se escribe.
pub(super) fn commits(event: &InputEvent, input: &Entity<InputState>, cx: &App) -> bool {
    match event {
        InputEvent::PressEnter { .. } | InputEvent::Blur => true,
        InputEvent::Change => input.read(cx).value().contains(','),
        InputEvent::Focus => false,
    }
}

/// Patrones escritos en el campo, que se vacía.
pub(super) fn take(input: &Entity<InputState>, window: &mut Window, cx: &mut App) -> Vec<String> {
    let patterns = parse_patterns(&input.read(cx).value());
    if !input.read(cx).value().is_empty() {
        input.update(cx, |state, cx| state.set_value("", window, cx));
    }
    patterns
}

/// Chips y campo; `remove` recibe el índice.
pub(super) fn field(
    id: &'static str,
    patterns: &[String],
    input: &Entity<InputState>,
    invalid: bool,
    remove: fn(&mut SettingsView, usize, &mut Window, &mut Context<'_, SettingsView>),
    window: &Window,
    cx: &mut Context<'_, SettingsView>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    let focused = input.read(cx).focus_handle(cx).is_focused(window);
    let last = patterns.len().checked_sub(1);
    let state = input.clone();
    let chips: Vec<AnyElement> = patterns
        .iter()
        .enumerate()
        .map(|(index, pattern)| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_xxs())
                .h(metrics.control_height_xs())
                .pl(metrics.spacing_sm())
                .pr(metrics.spacing_xxs())
                .rounded(metrics.radius_full())
                .bg(ui.ghost_active)
                .text_size(metrics.text_sm())
                .child(pattern.clone())
                .child(
                    IconButton::new(format!("{id}-remove-{index}"), icons::CLOSE)
                        .size_px(metrics.control_icon_md())
                        .aria_label(SharedString::from(format!("Quitar {pattern}")))
                        .on_click(
                            cx.listener(move |this, _, window, cx| remove(this, index, window, cx)),
                        ),
                )
                .into_any_element()
        })
        .collect();
    well(div(), focused, invalid, cx)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(metrics.spacing_xs())
        .p(metrics.spacing_xs())
        .font_family(mono)
        .children(chips)
        .child(
            div()
                .flex_1()
                .min_w(metrics.font_size * 8.0)
                .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "backspace"
                        && let Some(last) = last
                        && state.read(cx).value().is_empty()
                    {
                        remove(this, last, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(
                    TextField::new(input.clone())
                        .size(ControlSize::Xs)
                        .borderless()
                        .aria_label("Añadir patrón")
                        .full_width(),
                ),
        )
        .into_any_element()
}
