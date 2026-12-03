//! Sección Atajos: lista filtrable de acciones con su atajo, captura en la
//! fila, quitar y restablecer.

use axf_ui::components::{ControlSize, IconButton, Kbd, Pill, TextField, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::controls::{error, hint, section_title};
use crate::actions::{ActionSpec, REGISTRY};
use crate::fuzzy;
use crate::keymap::{Keymap, format_chord};

impl SettingsView {
    pub(super) fn render_shortcuts(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let query = self.shortcut_query.read(cx).value().to_string();
        let keymap = self.draft.keymap();
        let mut matches: Vec<(i32, usize, &'static ActionSpec)> = REGISTRY
            .iter()
            .filter(|spec| spec.available())
            .enumerate()
            .filter_map(|(index, spec)| {
                let chords = keymap.display_for(spec.id).unwrap_or_default();
                let haystack = format!("{} {} {chords}", spec.label, spec.id);
                fuzzy::score(&query, &haystack).map(|found| (found.score, index, spec))
            })
            .collect();
        matches.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let rows: Vec<AnyElement> = matches
            .into_iter()
            .map(|(_, index, spec)| self.shortcut_row(index, spec, &keymap, cx))
            .collect();
        let empty = rows.is_empty();
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Atajos",
                "Los atajos de la app necesitan Ctrl, Alt o una tecla de función; Ctrl+C, \
                 Ctrl+D y Ctrl+Z quedan para la terminal.",
                cx,
            ))
            .child(
                div().pb(metrics.spacing_sm()).child(
                    TextField::new(self.shortcut_query.clone())
                        .prefix_icon(icons::SEARCH)
                        .cleanable(true)
                        .aria_label("Filtrar atajos")
                        .full_width(),
                ),
            )
            .when_some(self.shortcut_error.clone(), |this, message| {
                this.child(error(message, cx))
            })
            .child(div().flex().flex_col().children(rows))
            .when(empty, |this| {
                this.child(hint("Ninguna acción coincide.", cx))
            })
            .into_any_element()
    }

    fn shortcut_row(
        &self,
        index: usize,
        spec: &'static ActionSpec,
        keymap: &Keymap,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let capturing = self
            .capture
            .as_ref()
            .is_some_and(|capture| capture.action == spec.id);
        let custom = self.draft.is_custom_binding(spec.id);
        let chords = keymap.chords_for(spec.id);
        let id = spec.id;
        let keys: AnyElement = if capturing {
            div()
                .text_size(metrics.font_size * 0.8125)
                .text_color(ui.accent)
                .child("Pulsa la combinación… (Esc cancela)")
                .into_any_element()
        } else if chords.is_empty() {
            div()
                .text_size(metrics.font_size * 0.8125)
                .text_color(ui.subtle)
                .child("Sin atajo")
                .into_any_element()
        } else {
            div()
                .flex()
                .gap(metrics.spacing_xs())
                .children(chords.iter().map(|chord| Kbd::new(format_chord(chord))))
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .when(capturing, |this| this.bg(ui.accent_soft))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_xs())
                            .child(div().text_size(metrics.font_size * 0.875).child(spec.label))
                            .when(custom, |this| {
                                this.child(Pill::new("Modificado", Tone::Info))
                            }),
                    )
                    .child(
                        div()
                            .text_size(metrics.font_size * 0.6875)
                            .text_color(ui.subtle)
                            .child(spec.id),
                    ),
            )
            .child(keys)
            .child(
                IconButton::new(format!("settings-shortcut-edit-{index}"), icons::KEYBOARD)
                    .size(ControlSize::Xs)
                    .tooltip("Cambiar atajo")
                    .aria_label("Cambiar atajo")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.capture.as_ref().is_some_and(|c| c.action == id) {
                            this.cancel_capture(cx);
                        } else {
                            this.begin_capture(id, cx);
                        }
                    })),
            )
            .child(
                IconButton::new(format!("settings-shortcut-unbind-{index}"), icons::CLOSE)
                    .size(ControlSize::Xs)
                    .tooltip("Quitar atajo")
                    .aria_label("Quitar atajo")
                    .disabled(chords.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel_capture(cx);
                        this.draft.unbind_action(id);
                        this.shortcut_error = None;
                        cx.notify();
                    })),
            )
            .child(
                IconButton::new(format!("settings-shortcut-reset-{index}"), icons::RESTART)
                    .size(ControlSize::Xs)
                    .tooltip("Restablecer el atajo de fábrica")
                    .aria_label("Restablecer atajo")
                    .disabled(!custom)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel_capture(cx);
                        this.draft.reset_action(id);
                        this.shortcut_error = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
