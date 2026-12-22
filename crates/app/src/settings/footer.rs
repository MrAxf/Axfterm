//! Pie del panel: cambios sin guardar, Descartar y Guardar, y encima los
//! avisos (conflicto con el archivo, confirmación o error) en tarjeta.

use axf_ui::components::{Button, ControlSize, Icon, IconButton, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use super::{Confirm, SettingsEvent, SettingsView};

impl SettingsView {
    pub(super) fn render_footer(&self, changes: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let can_save = (changes > 0 || self.draft.overwrite) && !self.saving;
        let notice = self
            .draft
            .notice
            .clone()
            .map(SharedString::from)
            .or_else(|| (changes == 0).then(|| "Sin cambios".into()))
            .filter(|_| !self.saving);
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_lg())
            .pt(metrics.spacing_md())
            .pb(metrics.spacing_lg())
            .text_size(metrics.text_sm())
            .when(self.saving, |this| {
                this.child(
                    Icon::new(icons::LOADER)
                        .size(IconSize::Sm)
                        .color(ui.muted)
                        .spin(true),
                )
                .child(div().text_color(ui.muted).child("Guardando…"))
            })
            .when(!self.saving && changes > 0, |this| {
                this.child(self.changes_button(changes, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(ui.subtle)
                    .children(notice),
            )
            .child(
                Button::new(
                    "settings-discard",
                    if changes > 0 { "Descartar" } else { "Cerrar" },
                )
                .ghost()
                .shortcut("Esc")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss))),
            )
            .child(
                Button::new("settings-save", "Guardar")
                    .primary()
                    .shortcut("Ctrl+S")
                    .disabled(!can_save)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .into_any_element()
    }

    /// «N cambios sin guardar»: abre la lista.
    fn changes_button(&self, changes: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let open = self.changes_open;
        let label = if changes == 1 {
            "1 cambio sin guardar".to_owned()
        } else {
            format!("{changes} cambios sin guardar")
        };
        div()
            .id("settings-changes-toggle")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .rounded(metrics.radius_md())
            .when(open, |this| this.bg(ui.ghost_hover))
            .hover(|this| this.bg(ui.ghost_hover))
            .cursor_pointer()
            // Con la lista abierta, el clic la cierra: sin esto, «fuera de
            // la tarjeta» la cerraría y el clic la volvería a abrir.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.changes_open = !open;
                cx.notify();
            }))
            .child(Self::changed_dot(cx))
            .child(label)
            .child(
                Icon::new(if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_UP
                })
                .size(IconSize::Xs)
                .color(ui.muted),
            )
            .into_any_element()
    }

    /// Aviso vigente, si lo hay: conflicto, confirmación o error.
    pub(super) fn render_banner(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if self.draft.conflict.is_some() {
            return Some(self.render_conflict(cx));
        }
        if let Some(confirm) = &self.confirm {
            return Some(self.render_confirm(confirm, cx));
        }
        let ui = theme::tokens(cx);
        let (first, rest) = self.draft.errors.split_first()?;
        let text = if rest.is_empty() {
            first.clone()
        } else {
            format!("{first} (y {} más)", rest.len())
        };
        Some(
            banner(text, ui.danger, cx)
                .child(
                    IconButton::new("settings-error-close", icons::CLOSE)
                        .size(ControlSize::Xs)
                        .aria_label("Cerrar aviso")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.draft.errors.clear();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    fn render_conflict(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let ui = theme::tokens(cx);
        banner(
            "config.toml cambió fuera del panel mientras editabas.",
            ui.warning,
            cx,
        )
        .child(
            Button::new("settings-conflict-reload", "Recargar")
                .small()
                .secondary()
                .tooltip("Descarta tus cambios y carga el archivo")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.draft.reload_external();
                    this.after_reload(window, cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("settings-conflict-keep", "Seguir editando")
                .small()
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.draft.keep_editing();
                    cx.notify();
                })),
        )
        .child(
            Button::new("settings-conflict-overwrite", "Sobrescribir y guardar")
                .small()
                .danger()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.draft.allow_overwrite();
                    this.save(window, cx);
                })),
        )
        .into_any_element()
    }

    fn render_confirm(&self, confirm: &Confirm, cx: &mut Context<'_, Self>) -> AnyElement {
        let ui = theme::tokens(cx);
        let (text, action) = match confirm {
            Confirm::RestoreDefaults => (
                "¿Restaurar los valores por defecto? Se conservan los perfiles.".to_owned(),
                "Restaurar",
            ),
            Confirm::DeleteProfile(id) => {
                let name = self
                    .draft
                    .config()
                    .profile(id)
                    .map_or_else(|| id.to_string(), |profile| profile.name.clone());
                (format!("¿Borrar el perfil «{name}»?"), "Borrar")
            }
        };
        banner(text, ui.danger, cx)
            .child(
                Button::new("settings-confirm-cancel", "Cancelar")
                    .small()
                    .ghost()
                    .shortcut("Esc")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("settings-confirm-ok", action)
                    .small()
                    .danger()
                    .on_click(cx.listener(|this, _, window, cx| {
                        match this.confirm.take() {
                            Some(Confirm::RestoreDefaults) => {
                                this.draft.restore_defaults();
                                this.drop_stale_editor(window, cx);
                                this.sync_controls(window, cx);
                                this.preview(cx);
                            }
                            Some(Confirm::DeleteProfile(id)) => {
                                let result = this.draft.delete_profile(&id);
                                this.drop_stale_editor(window, cx);
                                this.report(result, cx);
                            }
                            None => {}
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

/// Aviso en tarjeta; quien llama añade los botones.
fn banner(
    text: impl Into<SharedString>,
    color: Hsla,
    cx: &Context<'_, SettingsView>,
) -> axf_ui::gpui::Div {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(metrics.spacing_sm())
        .mx(metrics.spacing_lg())
        .pl(metrics.spacing_md())
        .pr(metrics.spacing_sm())
        .py(metrics.spacing_sm())
        .rounded(metrics.radius_lg())
        .bg(color.opacity(0.12))
        .border_1()
        .border_color(color.opacity(0.4))
        .child(
            Icon::new(icons::ALERT_TRIANGLE)
                .size(IconSize::Sm)
                .color(color),
        )
        .child(div().flex_1().min_w_0().child(text.into()))
}
