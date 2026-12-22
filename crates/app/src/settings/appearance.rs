//! Sección Apariencia: tarjetas de tema con una miniatura de la app, variante
//! clara u oscura y grupo de texto y escala.

use axf_ui::components::{Button, Icon, IconSize, SegmentedControl};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};
use axf_ui::icons;
use axf_ui::theme::{self, Theme, ThemeVariant};

use super::SettingsView;
use super::catalog::Setting;
use super::draft::SettingsSection;
use super::draft::changes::Target;
use super::fields::active_fill;
use super::rows::{card, group_header};

impl SettingsView {
    pub(super) fn render_appearance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mut body = vec![self.render_themes(window, cx), self.render_variant(cx)];
        body.extend(self.render_groups(SettingsSection::Appearance, window, cx));
        body
    }

    fn render_themes(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let current = self.draft.config().ui.theme.clone();
        let themes = self.model.read(cx).themes.clone();
        // Descuenta el raíl, los márgenes del cuerpo y el borde del panel.
        let available = metrics.settings_width(window.viewport_size().width)
            - metrics.settings_rail_width()
            - metrics.spacing_lg()
            - metrics.spacing_sm()
            - metrics.hairline() * 2.0;
        let width = metrics.settings_theme_card_width(available);
        let cards: Vec<AnyElement> = themes
            .themes
            .iter()
            .enumerate()
            .map(|(index, theme)| {
                let card = self.theme_card(index, theme, theme.meta.name == current, cx);
                div().w(width).child(card).into_any_element()
            })
            .collect();
        let mut trailing = Setting::find("ui.theme")
            .map(|setting| self.setting_undo(setting, cx))
            .unwrap_or_default();
        trailing.push(
            Button::new("settings-themes", "Carpeta de temas")
                .xsmall()
                .ghost()
                .icon(icons::FOLDER_OPEN)
                .on_click(cx.listener(|this, _, _, cx| this.open_themes(cx)))
                .into_any_element(),
        );
        let target = Target::Setting("ui.theme");
        self.anchored(div().id("settings-row-ui.theme"), &target)
            .relative()
            .children(self.flash_layer(&target, cx))
            .child(group_header("Tema", trailing, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(metrics.spacing_sm())
                    .children(cards),
            )
            .into_any_element()
    }

    /// Oscuro o claro: cambia al tema hermano de la misma familia.
    fn render_variant(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let themes = &self.model.read(cx).themes;
        let meta = themes
            .find(&self.draft.config().ui.theme)
            .map(|theme| (theme.meta.family.clone(), theme.meta.variant));
        let light = meta
            .as_ref()
            .is_some_and(|(_, variant)| *variant == ThemeVariant::Light);
        let view = cx.entity().downgrade();
        let control = SegmentedControl::new("settings-variant")
            .options(["Oscuro", "Claro"])
            .selected(usize::from(light))
            .on_select(move |index, _, cx| {
                let wanted = if *index == 1 {
                    ThemeVariant::Light
                } else {
                    ThemeVariant::Dark
                };
                let Some((family, _)) = &meta else {
                    return;
                };
                view.update(cx, |this, cx| {
                    let name = this
                        .model
                        .read(cx)
                        .themes
                        .counterpart(family, wanted)
                        .map(|theme| theme.meta.name.clone());
                    if let Some(name) = name {
                        this.draft.set_theme(&name);
                        this.preview(cx);
                        cx.notify();
                    }
                })
                .ok();
            });
        let target = Target::Setting("ui.variant");
        let help = Setting::find("ui.variant").map_or("", |setting| setting.help);
        let row = self
            .anchored(div().id("settings-row-ui.variant"), &target)
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.settings_row_height())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm())
            .children(self.flash_layer(&target, cx))
            .child(
                div().flex_1().min_w_0().child("Variante").child(
                    div()
                        .text_size(metrics.text_xs())
                        .text_color(ui.subtle)
                        .child(help),
                ),
            )
            .child(control)
            .into_any_element();
        card(vec![row], cx)
    }

    /// Tarjeta de un tema: miniatura con sus colores, nombre y variante.
    fn theme_card(
        &self,
        index: usize,
        theme: &Theme,
        selected: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let name = theme.meta.name.clone();
        div()
            .id(("settings-theme", index))
            .flex()
            .flex_col()
            .gap(metrics.spacing_sm())
            .p(metrics.spacing_xs())
            .pb(metrics.spacing_sm())
            .rounded(metrics.radius_lg())
            .border_1()
            .cursor_pointer()
            .map(|this| {
                if selected {
                    this.bg(active_fill(ui))
                        .border_color(ui.accent_muted)
                        .shadow(vec![metrics.focus_glow(ui.glow)])
                } else {
                    this.bg(ui.background.opacity(0.55))
                        .border_color(ui.divider)
                        .hover(|this| this.border_color(ui.border_strong))
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.draft.set_theme(&name);
                this.preview(cx);
                cx.notify();
            }))
            .child(miniature(theme, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .px(metrics.spacing_xs())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(selected, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .child(theme.meta.name.clone()),
                    )
                    .map(|this| {
                        if selected {
                            this.child(Icon::new(icons::CHECK).size(IconSize::Sm).color(ui.accent))
                        } else {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(metrics.text_xs())
                                    .text_color(ui.subtle)
                                    .child(theme.meta.variant.label()),
                            )
                        }
                    }),
            )
            .into_any_element()
    }
}

/// La app en pequeño con los colores de `theme`: sidebar, pestaña y texto.
fn miniature(theme: &Theme, cx: &Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let swatch = theme.ui;
    let bar = |color: Hsla, width: f32| -> Div {
        div()
            .h(metrics.spacing_xs())
            .w(relative(width))
            .rounded(metrics.radius_sm())
            .bg(color)
    };
    let pane = |color: Hsla| {
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .p(metrics.spacing_xs())
            .rounded(metrics.radius_sm())
            .bg(color)
    };
    div()
        .flex()
        .gap(metrics.spacing_xs())
        .h(metrics.font_size * 5.0)
        .p(metrics.spacing_xs())
        .rounded(metrics.radius_md())
        .overflow_hidden()
        .bg(swatch.chrome)
        .child(
            pane(swatch.sidebar)
                .w(relative(0.28))
                .child(bar(swatch.accent, 0.7))
                .child(bar(swatch.subtle, 0.9))
                .child(bar(swatch.subtle, 0.6)),
        )
        .child(
            pane(swatch.background)
                .flex_1()
                .child(
                    bar(swatch.accent_soft, 0.4)
                        .h(metrics.spacing_sm())
                        .border_1()
                        .border_color(swatch.accent),
                )
                .child(bar(swatch.success, 0.55))
                .child(bar(swatch.text.opacity(0.75), 0.8))
                .child(bar(swatch.info, 0.35)),
        )
        .into_any_element()
}
