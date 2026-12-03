//! Pie del panel: estado del borrador, acciones de archivo, Descartar y
//! Guardar, más las bandas de conflicto y de confirmación.

use axf_ui::components::{Button, Icon, IconSize, Kbd, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use axf_ui::{icons, theme};

use super::{Confirm, SettingsEvent, SettingsView};

impl SettingsView {
    pub(super) fn render_footer(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let band = if self.draft.conflict.is_some() {
            Some(self.render_conflict(cx))
        } else {
            self.confirm
                .clone()
                .map(|confirm| self.render_confirm(confirm, cx))
        };
        let (status, color): (SharedString, Hsla) = if let Some(error) = self.draft.errors.first() {
            (error.clone().into(), ui.danger)
        } else if self.saving {
            ("Guardando…".into(), ui.muted)
        } else if let Some(notice) = &self.draft.notice {
            (notice.clone().into(), ui.muted)
        } else if self.draft.is_dirty() {
            ("Cambios sin guardar".into(), ui.warning)
        } else {
            ("Sin cambios".into(), ui.subtle)
        };
        let can_save = (self.draft.is_dirty() || self.draft.overwrite) && !self.saving;
        div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(ui.border.opacity(0.6))
            .when_some(band, |this, band| this.child(band))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_lg())
                    .py(metrics.spacing_sm())
                    .bg(ui.background.opacity(0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(metrics.font_size * 0.8125)
                            .text_color(color)
                            .child(status),
                    )
                    .child(
                        Button::new("settings-open-config", "config.toml")
                            .ghost()
                            .icon(icons::EXTERNAL_LINK)
                            .tooltip("Abrir config.toml en el editor del sistema")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let path = this.model.read(cx).paths.config.clone();
                                cx.open_with_system(&path);
                            })),
                    )
                    .child(
                        Button::new("settings-open-themes", "Temas")
                            .ghost()
                            .icon(icons::FOLDER_OPEN)
                            .tooltip("Abrir la carpeta de temas de usuario")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let path = this.model.read(cx).paths.themes.clone();
                                cx.open_with_system(&path);
                            })),
                    )
                    .child(
                        Button::new("settings-defaults", "Restaurar…")
                            .ghost()
                            .icon(icons::RESTART)
                            .tooltip("Valores por defecto (conserva los perfiles)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm = Some(Confirm::RestoreDefaults);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("settings-discard", "Descartar")
                            .secondary()
                            .shortcut("Esc")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss))),
                    )
                    .child(
                        Button::new("settings-save", "Guardar")
                            .primary()
                            .shortcut("Ctrl+S")
                            .disabled(!can_save)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_conflict(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        band(
            "config.toml cambió fuera del panel mientras editabas.",
            Tone::Warning,
            cx,
        )
        .child(
            Button::new("settings-conflict-reload", "Recargar")
                .secondary()
                .tooltip("Descarta el borrador y carga el archivo")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.draft.reload_external();
                    this.sync_controls(window, cx);
                    this.model
                        .update(cx, |model, cx| model.set_preview(None, cx));
                    cx.notify();
                })),
        )
        .child(
            Button::new("settings-conflict-keep", "Seguir editando")
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.draft.keep_editing();
                    cx.notify();
                })),
        )
        .child(
            Button::new("settings-conflict-overwrite", "Sobrescribir y guardar")
                .danger()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.draft.allow_overwrite();
                    this.save(window, cx);
                })),
        )
        .into_any_element()
    }

    fn render_confirm(&self, confirm: Confirm, cx: &mut Context<'_, Self>) -> AnyElement {
        let text: SharedString = match &confirm {
            Confirm::RestoreDefaults => {
                "¿Restaurar los valores por defecto? Se conservan los perfiles.".into()
            }
            Confirm::DeleteProfile(id) => {
                let name = self
                    .draft
                    .config()
                    .profile(id)
                    .map_or_else(|| id.to_string(), |profile| profile.name.clone());
                format!("¿Borrar el perfil «{name}»?").into()
            }
        };
        band(text, Tone::Danger, cx)
            .child(Kbd::new("Esc"))
            .child(
                Button::new("settings-confirm-cancel", "Cancelar")
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("settings-confirm-ok", "Confirmar")
                    .danger()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        match this.confirm.take() {
                            Some(Confirm::RestoreDefaults) => {
                                this.draft.restore_defaults();
                                this.sync_controls(window, cx);
                                this.preview(cx);
                            }
                            Some(Confirm::DeleteProfile(id)) => this.delete_profile(&id, cx),
                            None => {}
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

/// Banda de aviso con icono y texto; el llamador añade los botones.
fn band(
    text: impl Into<SharedString>,
    tone: Tone,
    cx: &Context<'_, SettingsView>,
) -> axf_ui::gpui::Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let color = tone.color(ui);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .px(metrics.spacing_lg())
        .py(metrics.spacing_sm())
        .bg(color.opacity(0.12))
        .border_b_1()
        .border_color(color.opacity(0.4))
        .child(
            Icon::new(icons::ALERT_TRIANGLE)
                .size(IconSize::Sm)
                .color(color),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(metrics.font_size * 0.8125)
                .child(text.into()),
        )
}
