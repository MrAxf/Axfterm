//! Sección Atajos: acciones agrupadas por área, filtro por texto y por
//! estado, y captura en la propia fila (con «Reasignar» si está ocupado).

use axf_ui::components::{
    Button, ControlSize, EmptyState, Icon, IconButton, IconSize, Kbd, Pill, TextField, Tone,
    text_tooltip,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Div, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::draft::changes::Target;
use super::fields::well;
use super::rows::group;
use super::search::contains_all;
use crate::actions::{ActionSpec, REGISTRY};
use crate::keymap::{Keymap, format_chord};

/// Áreas, por prefijo del id de la acción. Lo que no encaja es de la app.
const AREAS: [(&str, &[&str]); 7] = [
    ("Terminales", &["tab", "terminal"]),
    ("Paneles", &["pane"]),
    ("Agentes", &["agents"]),
    ("Proyectos y barra lateral", &["project", "ssh", "sidebar"]),
    (
        "Panel derecho",
        &["dock", "explorer", "containers", "ports"],
    ),
    ("Git", &["git"]),
    (APP_AREA, &[]),
];
const APP_AREA: &str = "Aplicación";

/// Área de una acción.
fn area_of(id: &str) -> &'static str {
    let prefix = id.split('.').next().unwrap_or_default();
    AREAS
        .iter()
        .find(|(_, prefixes)| prefixes.contains(&prefix))
        .map_or(APP_AREA, |(area, _)| area)
}

/// Qué acciones se ven.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ShortcutFilter {
    #[default]
    All,
    Custom,
    Unbound,
}

impl ShortcutFilter {
    const ALL: [(Self, &str); 3] = [
        (Self::All, "Todos"),
        (Self::Custom, "Modificados"),
        (Self::Unbound, "Sin atajo"),
    ];
}

impl SettingsView {
    fn shortcut_passes(&self, filter: ShortcutFilter, spec: &ActionSpec, keymap: &Keymap) -> bool {
        match filter {
            ShortcutFilter::All => true,
            ShortcutFilter::Custom => self.draft.is_custom_binding(spec.id),
            ShortcutFilter::Unbound => keymap.chords_for(spec.id).is_empty(),
        }
    }

    pub(super) fn render_shortcuts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let keymap = self.draft.keymap();
        let query = self.shortcut_query.read(cx).value().to_string();
        let capturing = self.capture.as_ref().map(|capture| capture.action);
        let visible: Vec<&'static ActionSpec> = REGISTRY
            .iter()
            .filter(|spec| spec.available())
            .filter(|spec| {
                capturing == Some(spec.id)
                    || self.shortcut_passes(self.shortcut_filter, spec, &keymap)
            })
            .filter(|spec| {
                let chords = keymap.display_for(spec.id).unwrap_or_default();
                contains_all(&format!("{} {} {chords}", spec.label, spec.id), &query)
            })
            .collect();
        let mut body = vec![self.render_shortcut_bar(&keymap, window, cx)];
        for (area, _) in AREAS {
            let rows: Vec<AnyElement> = visible
                .iter()
                .filter(|spec| area_of(spec.id) == area)
                .map(|spec| self.shortcut_row(spec, &keymap, cx))
                .collect();
            if !rows.is_empty() {
                body.push(group(area, None, rows, cx));
            }
        }
        if visible.is_empty() {
            body.push(
                EmptyState::new(
                    icons::KEYBOARD,
                    "Ninguna acción coincide",
                    "Prueba con otro nombre o quita el filtro.",
                )
                .ring()
                .into_any_element(),
            );
        }
        body
    }

    fn render_shortcut_bar(
        &self,
        keymap: &Keymap,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let focused = self
            .shortcut_query
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let pills = ShortcutFilter::ALL.into_iter().map(|(filter, label)| {
            let count = REGISTRY
                .iter()
                .filter(|spec| spec.available() && self.shortcut_passes(filter, spec, keymap))
                .count();
            let on = self.shortcut_filter == filter;
            div()
                .id(label)
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_xs())
                .h(metrics.control_height_sm())
                .px(metrics.spacing_md())
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(if on { ui.accent_muted } else { ui.divider })
                .text_size(metrics.text_sm())
                .text_color(if on { ui.text } else { ui.muted })
                .cursor_pointer()
                .map(|this| {
                    if on {
                        this.bg(ui.accent_soft).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        this.hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shortcut_filter = filter;
                    cx.notify();
                }))
                .child(label)
                .child(div().text_color(ui.subtle).child(count.to_string()))
        });
        let field: Div = well(div(), focused, false, cx)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .child(Icon::new(icons::FILTER).size(IconSize::Sm).color(ui.subtle))
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(self.shortcut_query.clone())
                        .size(ControlSize::Sm)
                        .borderless()
                        .cleanable(true)
                        .aria_label("Filtrar atajos")
                        .full_width(),
                ),
            );
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .child(field)
            .children(pills)
            .into_any_element()
    }

    fn shortcut_row(
        &self,
        spec: &'static ActionSpec,
        keymap: &Keymap,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let id = spec.id;
        let target = Target::Shortcut(id);
        let capturing = self
            .capture
            .as_ref()
            .is_some_and(|capture| capture.action == id);
        let custom = self.draft.is_custom_binding(id);
        let changed = {
            let (old, now) = (&self.draft.base().keymap, &self.draft.config().keymap);
            let unbound =
                |config: &axf_config::KeymapConfig| config.unbind.iter().any(|entry| entry == id);
            old.bindings.get(id) != now.bindings.get(id) || unbound(old) != unbound(now)
        };
        let chords = keymap.chords_for(id);
        let row = div().flex().items_center().gap(metrics.spacing_xs()).child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(metrics.spacing_sm())
                .child(
                    div()
                        .id(SharedString::from(format!("settings-shortcut-label-{id}")))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .tooltip(text_tooltip(id))
                        .child(spec.label),
                )
                .when(custom, |this| {
                    this.child(Pill::new("Modificado", Tone::Info))
                })
                .when(changed, |this| this.child(Self::changed_dot(cx))),
        );
        let row = if capturing {
            row.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .text_size(metrics.text_sm())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.accent)
                    .child(
                        div()
                            .size(metrics.status_dot())
                            .rounded(metrics.radius_full())
                            .bg(ui.accent),
                    )
                    .child("Pulsa la combinación"),
            )
            .child(
                Button::new("settings-capture-cancel", "Cancelar")
                    .xsmall()
                    .ghost()
                    .shortcut("Esc")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_capture(cx))),
            )
        } else {
            row.child(self.shortcut_tools(spec, custom, !chords.is_empty(), cx))
                .child(
                    div()
                        .id(SharedString::from(format!("settings-shortcut-{id}")))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .min_h(metrics.control_height_xs())
                        .px(metrics.spacing_sm())
                        .rounded(metrics.radius_md())
                        .border_1()
                        .border_color(ui.divider.opacity(0.0))
                        .hover(|this| this.bg(ui.ghost_hover).border_color(ui.divider))
                        .cursor_pointer()
                        .tooltip(text_tooltip("Cambiar atajo"))
                        .on_click(cx.listener(move |this, _, _, cx| this.begin_capture(id, cx)))
                        .map(|this| {
                            if chords.is_empty() {
                                this.text_size(metrics.text_sm())
                                    .text_color(ui.subtle)
                                    .child("Sin atajo")
                            } else {
                                this.children(
                                    chords.iter().map(|chord| Kbd::new(format_chord(chord))),
                                )
                            }
                        }),
                )
        };
        let clash = self.clash.as_ref().filter(|_| capturing).map(|clash| {
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .text_size(metrics.text_sm())
                .text_color(ui.danger)
                .child(
                    Icon::new(icons::ALERT_CIRCLE)
                        .size(IconSize::Sm)
                        .color(ui.danger),
                )
                .child(div().flex_1().min_w_0().child(clash.message.clone()))
                .when(clash.taken.is_some(), |this| {
                    this.child(
                        Button::new("settings-capture-steal", "Reasignar")
                            .xsmall()
                            .danger()
                            .on_click(cx.listener(|this, _, _, cx| this.steal_shortcut(cx))),
                    )
                })
        });
        self.anchored(
            div()
                .id(SharedString::from(format!("settings-shortcut-row-{id}")))
                .group("shortcut"),
            &target,
        )
        .relative()
        .flex()
        .flex_col()
        .justify_center()
        .gap(metrics.spacing_xs())
        .min_h(metrics.control_height_md())
        .pl(metrics.spacing_md())
        .pr(metrics.spacing_xs())
        .py(metrics.spacing_xxs())
        .rounded(metrics.radius_md())
        .when(capturing, |this| this.bg(ui.accent_soft))
        .children(self.flash_layer(&target, cx))
        .child(row)
        .children(clash)
        .into_any_element()
    }

    /// Restablecer y quitar: salen al pasar por la fila.
    fn shortcut_tools(
        &self,
        spec: &'static ActionSpec,
        custom: bool,
        bound: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let id = spec.id;
        let factory = if spec.keys.is_empty() {
            "Sin atajo".to_owned()
        } else {
            let chords: Vec<String> = spec.keys.iter().map(|key| format_chord(key)).collect();
            chords.join(", ")
        };
        div()
            .flex()
            .flex_shrink_0()
            .invisible()
            .group_hover("shortcut", |this| this.visible())
            .when(custom, |this| {
                this.child(
                    IconButton::new(format!("settings-shortcut-reset-{id}"), icons::RESTART)
                        .size(ControlSize::Xs)
                        .tooltip(format!("De fábrica: {factory}"))
                        .aria_label("Restablecer atajo")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel_capture(cx);
                            this.draft.reset_action(id);
                            cx.notify();
                        })),
                )
            })
            .when(bound, |this| {
                this.child(
                    IconButton::new(format!("settings-shortcut-unbind-{id}"), icons::CLOSE)
                        .size(ControlSize::Xs)
                        .tooltip("Quitar atajo")
                        .aria_label("Quitar atajo")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel_capture(cx);
                            this.draft.unbind_action(id);
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_fall_in_their_area() {
        assert_eq!(area_of("tab.new"), "Terminales");
        assert_eq!(area_of("dock.move_panel_up"), "Panel derecho");
        assert_eq!(area_of("palette.open"), APP_AREA);
        for (area, _) in AREAS {
            assert!(
                REGISTRY.iter().any(|spec| area_of(spec.id) == area),
                "área vacía: {area}"
            );
        }
    }
}
