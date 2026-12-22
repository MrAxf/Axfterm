//! Marco del panel: cabecera con el buscador y el menú, raíl de secciones y
//! título de la sección con su interruptor principal.

use axf_ui::components::{
    ControlSize, Icon, IconButton, IconSize, Kbd, MenuEntry, PopupMenuExt as _, TextField,
};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, Context, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::catalog::{Control, Setting};
use super::draft::SettingsSection;
use super::draft::changes::{Change, Target};
use super::fields::{active_fill, well_fill};
use super::{Confirm, SettingsEvent, SettingsView};

/// Icono y subtítulo de cada sección, en el orden del raíl.
const SECTIONS: [(SettingsSection, &str, &str); 9] = [
    (
        SettingsSection::Appearance,
        icons::PALETTE,
        "La interfaz y las terminales comparten tema. Los cambios se ven al momento.",
    ),
    (
        SettingsSection::Terminal,
        icons::TERMINAL_PROMPT,
        "Tipografía y comportamiento de todas las terminales.",
    ),
    (
        SettingsSection::Profiles,
        icons::TERMINAL,
        "Cada perfil es una línea de comando. Las pestañas abiertas conservan el suyo hasta \
         reiniciarlas.",
    ),
    (
        SettingsSection::Shortcuts,
        icons::KEYBOARD,
        "Necesitan Ctrl, Alt o una tecla de función. Ctrl+C, Ctrl+D y Ctrl+Z son de la terminal.",
    ),
    (
        SettingsSection::Agents,
        icons::ROBOT,
        "Se detectan en local, sin red.",
    ),
    (
        SettingsSection::Files,
        icons::FILE_TREE,
        "Qué muestra el explorador y con qué se abre cada tipo de archivo.",
    ),
    (
        SettingsSection::Containers,
        icons::CONTAINER,
        "Docker o Podman del proyecto, en local o en su distro WSL. Solo se consulta con la sección \
         a la vista.",
    ),
    (
        SettingsSection::Ports,
        icons::PLUG_CONNECTED,
        "Puertos TCP en escucha del proyecto o de todo el equipo. Solo se leen con la sección a la \
         vista.",
    ),
    (
        SettingsSection::Git,
        icons::GIT_BRANCH,
        "Cambios del proyecto, en local o en su distro WSL. Las consultas automáticas no usan la red.",
    ),
];

/// Primera sección de cada grupo del raíl y título del grupo.
const RAIL_GROUPS: [(SettingsSection, &str); 2] = [
    (SettingsSection::Appearance, "General"),
    (SettingsSection::Files, "Panel derecho"),
];

impl SettingsView {
    pub(super) fn render_header(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let view = cx.entity().downgrade();
        let menu = KitButton::new("settings-more")
            .icon(KitIcon::default().path(icons::DOTS))
            .ghost()
            .small()
            .tooltip("Más opciones")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (config, themes, restore) = (view.clone(), view.clone(), view.clone());
                menu.entry(
                    MenuEntry::new("Abrir config.toml")
                        .icon(icons::EXTERNAL_LINK)
                        .on_click(move |_, _, cx| {
                            config.update(cx, |this, cx| this.open_config(cx)).ok();
                        }),
                )
                .entry(
                    MenuEntry::new("Abrir la carpeta de temas")
                        .icon(icons::FOLDER_OPEN)
                        .on_click(move |_, _, cx| {
                            themes.update(cx, |this, cx| this.open_themes(cx)).ok();
                        }),
                )
                .separator()
                .entry(
                    MenuEntry::new("Restaurar valores por defecto…")
                        .icon(icons::RESTART)
                        .on_click(move |_, _, cx| {
                            restore
                                .update(cx, |this, cx| {
                                    this.confirm = Some(Confirm::RestoreDefaults);
                                    cx.notify();
                                })
                                .ok();
                        }),
                )
            });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_lg())
            .pt(metrics.spacing_lg())
            .pb(metrics.spacing_md())
            .child(
                div()
                    .flex_shrink_0()
                    .size(metrics.control_height_md())
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(metrics.radius_md())
                    .bg(ui.accent_soft)
                    .border_1()
                    .border_color(ui.accent_muted)
                    .child(
                        Icon::new(icons::SETTINGS)
                            .size(IconSize::Md)
                            .color(ui.accent),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(metrics.spacing_xs())
                    .child(
                        div()
                            .text_size(metrics.palette_label_size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Ajustes"),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child("Se guardan en config.toml"),
                    ),
            )
            .child(self.render_query(window, cx))
            .child(menu)
            .child(
                IconButton::new("settings-close", icons::CLOSE)
                    .size(ControlSize::Sm)
                    .tooltip("Cerrar · Esc")
                    .aria_label("Cerrar ajustes")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss))),
            )
            .into_any_element()
    }

    fn render_query(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let input = self.query.read(cx);
        let focused = input.focus_handle(cx).is_focused(window);
        let empty = input.value().is_empty();
        div()
            .id("settings-query")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .w(metrics.settings_search_width())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .rounded(metrics.radius_md())
            .bg(well_fill(ui))
            .border_1()
            .border_color(if focused { ui.accent_muted } else { ui.divider })
            .when(focused, |this| {
                this.shadow(vec![metrics.focus_glow(ui.glow)])
            })
            // ↑, ↓ y Enter recorren los resultados sin salir del campo.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() || !this.searching(cx) {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "down" => this.move_hit(1, window, cx),
                    "up" => this.move_hit(-1, window, cx),
                    "enter" => this.open_hit(this.hit, window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                Icon::new(icons::SEARCH)
                    .size(IconSize::Sm)
                    .color(if focused { ui.muted } else { ui.subtle }),
            )
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(self.query.clone())
                        .size(ControlSize::Sm)
                        .borderless()
                        .aria_label("Buscar en los ajustes")
                        .full_width(),
                ),
            )
            .when(empty, |this| this.child(Kbd::new("Ctrl+F")))
            .when(!empty, |this| {
                this.child(
                    IconButton::new("settings-query-clear", icons::CLOSE)
                        .size(ControlSize::Xs)
                        .aria_label("Borrar búsqueda")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.clear_query(window, cx);
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    pub(super) fn open_config(&mut self, cx: &mut Context<'_, Self>) {
        let path = self.model.read(cx).paths.config.clone();
        cx.open_with_system(&path);
    }

    pub(super) fn open_themes(&mut self, cx: &mut Context<'_, Self>) {
        let path = self.model.read(cx).paths.themes.clone();
        cx.open_with_system(&path);
    }

    /// Raíl: la sección activa en tarjeta con halo; punto si tiene cambios y
    /// «off» si está desactivada.
    pub(super) fn render_rail(&self, changes: &[Change], cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let searching = self.searching(cx);
        let config = self.draft.config();
        let mut rail = div()
            .id("settings-rail")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(metrics.settings_rail_width())
            .gap(metrics.spacing_xxs())
            .overflow_y_scroll()
            .pt(metrics.spacing_xs())
            .pb(metrics.spacing_sm())
            .pl(metrics.spacing_lg())
            .pr(metrics.spacing_sm());
        for (index, (section, icon, _)) in SECTIONS.into_iter().enumerate() {
            if let Some((_, title)) = RAIL_GROUPS.iter().find(|(first, _)| *first == section) {
                rail = rail.child(
                    div()
                        .px(metrics.spacing_sm())
                        .pb(metrics.spacing_xs())
                        .when(index > 0, |this| this.pt(metrics.spacing_md()))
                        .text_size(metrics.text_xs())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui.subtle)
                        .child(*title),
                );
            }
            let on = section == self.section && !searching;
            let off = Setting::master(section).is_some_and(|setting| match setting.control {
                Control::Switch { get, .. } => !get(config),
                _ => false,
            });
            let changed = changes.iter().any(|change| change.section == section);
            rail = rail.child(
                div()
                    .id(("settings-section", index))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .h(metrics.control_height_md())
                    .px(metrics.spacing_sm())
                    .rounded(metrics.radius_lg())
                    .border_1()
                    .cursor_pointer()
                    .map(|this| {
                        if on {
                            this.bg(active_fill(ui))
                                .border_color(ui.accent_muted)
                                .shadow(vec![metrics.focus_glow(ui.glow)])
                                .text_color(ui.text)
                                .font_weight(FontWeight::SEMIBOLD)
                        } else {
                            this.border_color(ui.border.opacity(0.0))
                                .text_color(ui.muted)
                                .hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_section(section, window, cx);
                    }))
                    .child(Icon::new(icon).size(IconSize::Sm).color(if on {
                        ui.accent
                    } else {
                        ui.muted
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(section.label()),
                    )
                    .when(off, |this| {
                        this.child(
                            div()
                                .px(metrics.spacing_xs())
                                .rounded(metrics.radius_full())
                                .bg(ui.divider)
                                .text_size(metrics.text_xs())
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(ui.subtle)
                                .child("off"),
                        )
                    })
                    .when(changed, |this| this.child(Self::changed_dot(cx))),
            );
        }
        rail.into_any_element()
    }

    /// Título y subtítulo de la sección, con su interruptor principal.
    pub(super) fn render_title(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let subtitle = SECTIONS
            .iter()
            .find(|(section, ..)| *section == self.section)
            .map_or("", |(_, _, subtitle)| subtitle);
        let master = Setting::master(self.section);
        let row = div()
            .id("settings-title")
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .when_some(master, |this, setting| {
                let target = Target::Setting(setting.key);
                self.anchored(this, &target)
                    .children(self.flash_layer(&target, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(metrics.text_title())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.section.label()),
                    )
                    .child(
                        div()
                            .text_size(metrics.text_sm())
                            .text_color(ui.muted)
                            .child(subtitle),
                    ),
            );
        match master {
            Some(setting) => row
                .children(self.setting_undo(setting, cx))
                .child(self.control(setting, cx)),
            None => row,
        }
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_is_in_the_rail_in_order() {
        let rail: Vec<SettingsSection> = SECTIONS.iter().map(|(section, ..)| *section).collect();
        assert_eq!(rail, SettingsSection::ALL);
    }
}
