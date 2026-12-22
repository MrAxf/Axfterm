//! Filas de ajuste y tarjetas de grupo: etiqueta y ayuda a la izquierda,
//! control a la derecha; punto y «Volver a…» si el valor no está guardado.

use axf_ui::components::{Button, ControlSize, IconButton};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, Div, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::catalog::{CONFIG_ONLY, Control, Place, SETTINGS, Setting, groups};
use super::draft::SettingsSection;
use super::draft::changes::{Target, Undo};
use super::{FLASH, SettingsView, chips};

impl SettingsView {
    /// Punto de «sin guardar».
    pub(super) fn changed_dot(cx: &App) -> AnyElement {
        let metrics = theme::metrics(cx);
        div()
            .flex_shrink_0()
            .size(metrics.status_dot())
            .rounded(metrics.radius_full())
            .bg(theme::tokens(cx).warning)
            .into_any_element()
    }

    /// Deja que la vista se desplace hasta la fila a la que se salta.
    pub(super) fn anchored(&self, row: Stateful<Div>, target: &Target) -> Stateful<Div> {
        let here = self
            .flash
            .as_ref()
            .is_some_and(|flash| flash.target == *target);
        row.anchor_scroll(here.then(|| self.anchor.clone()))
    }

    /// Capa de destello de la fila a la que se acaba de saltar.
    pub(super) fn flash_layer(&self, target: &Target, cx: &App) -> Option<AnyElement> {
        let flash = self
            .flash
            .as_ref()
            .filter(|flash| flash.target == *target)?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        Some(
            div()
                .absolute()
                .inset_0()
                .rounded(metrics.radius_md())
                .bg(ui.accent_soft)
                .border_1()
                .border_color(ui.accent_muted)
                .with_animation(
                    ("settings-flash", flash.serial),
                    Animation::new(FLASH),
                    // Quieto al principio, para encontrarlo, y luego se va.
                    |layer, delta| layer.opacity(((1.0 - delta) / 0.6).min(1.0)),
                )
                .into_any_element(),
        )
    }

    /// Botón «Volver a <valor guardado>».
    pub(super) fn undo_button(
        &self,
        id: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
        undo: Undo,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        IconButton::new(id, icons::UNDO)
            .size(ControlSize::Xs)
            .tooltip(tooltip)
            .aria_label("Volver al valor guardado")
            .on_click(cx.listener(move |this, _, window, cx| this.undo(&undo, window, cx)))
            .into_any_element()
    }

    /// Punto y botón de deshacer de un ajuste, si tiene cambios.
    pub(super) fn setting_undo(
        &self,
        setting: &'static Setting,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        if !self.draft.is_changed(setting) {
            return Vec::new();
        }
        let saved = (setting.show)(self.draft.base());
        vec![
            Self::changed_dot(cx),
            self.undo_button(
                format!("settings-undo-{}", setting.key),
                format!("Volver a {saved}"),
                Undo::Setting(setting.key),
                cx,
            ),
        ]
    }

    /// Fila de un ajuste de la tabla.
    pub(super) fn setting_row(
        &self,
        setting: &'static Setting,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let target = Target::Setting(setting.key);
        let enabled = setting.enabled(self.draft.config());
        let changed = self.draft.is_changed(setting);
        let label = div()
            .flex_1()
            .min_w_0()
            .when(!enabled, |this| this.opacity(0.45))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .child(setting.label)
                    .when(changed, |this| this.child(Self::changed_dot(cx))),
            )
            .when(!setting.help.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(metrics.text_xs())
                        .text_color(ui.subtle)
                        .child(setting.help),
                )
            });
        let undo = changed.then(|| {
            let saved = (setting.show)(self.draft.base());
            self.undo_button(
                format!("settings-undo-{}", setting.key),
                format!("Volver a {saved}"),
                Undo::Setting(setting.key),
                cx,
            )
        });
        // Los chips no caben a la derecha: van debajo, a todo el ancho.
        let wide = matches!(setting.control, Control::Exclude);
        let row = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .child(label)
            .children(undo)
            .when(!wide, |this| this.child(self.control(setting, cx)));
        let frame = div()
            .id(SharedString::from(format!("settings-row-{}", setting.key)))
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.settings_row_height())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm());
        self.anchored(frame, &target)
            .children(self.flash_layer(&target, cx))
            .child(row)
            .when(wide, |this| {
                this.child(chips::field(
                    "settings-exclude",
                    &self.draft.config().files.exclude,
                    &self.exclude_input,
                    false,
                    |this, index, _, cx| {
                        this.draft.remove_files_exclude(index);
                        cx.notify();
                    },
                    window,
                    cx,
                ))
            })
            .into_any_element()
    }

    /// Grupos de filas de una sección, según la tabla.
    pub(super) fn render_groups(
        &self,
        section: SettingsSection,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        groups(section)
            .into_iter()
            .map(|title| {
                let rows: Vec<AnyElement> = SETTINGS
                    .iter()
                    .filter(|setting| {
                        setting.section == section && setting.place == Place::Group(title)
                    })
                    .map(|setting| self.setting_row(setting, window, cx))
                    .collect();
                let trailing = (title == CONFIG_ONLY).then(|| {
                    Button::new("settings-config-only", "Abrir config.toml")
                        .xsmall()
                        .ghost()
                        .icon(icons::EXTERNAL_LINK)
                        .on_click(cx.listener(|this, _, _, cx| this.open_config(cx)))
                        .into_any_element()
                });
                group(title, trailing, rows, cx)
            })
            .collect()
    }
}

/// Título de grupo; `trailing` va a la derecha.
pub(super) fn group_header(
    title: impl Into<SharedString>,
    trailing: impl IntoIterator<Item = AnyElement>,
    cx: &App,
) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .min_h(metrics.control_height_xs())
        .px(metrics.spacing_xs())
        .pb(metrics.spacing_xs())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(metrics.text_xs())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.subtle)
                .child(title.into()),
        )
        .children(trailing)
}

/// Filas en una tarjeta, separadas por líneas que no tocan el borde.
pub(super) fn card(rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mut card = div()
        .flex()
        .flex_col()
        .p(metrics.spacing_xs())
        .rounded(metrics.radius_lg())
        .bg(ui.background.opacity(0.55))
        .border_1()
        .border_color(ui.divider);
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            card = card.child(
                div()
                    .flex_shrink_0()
                    .h(metrics.hairline())
                    .mx(metrics.spacing_md())
                    .bg(ui.divider),
            );
        }
        card = card.child(row);
    }
    card.into_any_element()
}

/// Grupo: título y tarjeta.
pub(super) fn group(
    title: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    div()
        .child(group_header(title, trailing, cx))
        .child(card(rows, cx))
        .into_any_element()
}
