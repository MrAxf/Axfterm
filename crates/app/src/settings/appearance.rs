//! Sección Apariencia: tema, variante claro/oscuro, fuente, tamaño y escala
//! de la interfaz.

use axf_ui::components::{SegmentedControl, SelectField};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::theme::{self, Theme, ThemeVariant};

use super::SettingsView;
use super::controls::{row, section_title, slider};

impl SettingsView {
    pub(super) fn render_appearance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let config = self.draft.config().clone();
        let themes = self.model.read(cx).themes.clone();
        let current = themes.find(&config.ui.theme).cloned();
        let available = metrics.settings_width(window.viewport_size().width)
            - metrics.settings_rail_width()
            - metrics.spacing_xl() * 2.0
            // Bordes de las tarjetas y canal de la barra de scroll.
            - metrics.spacing_md();
        let card_width = metrics.settings_theme_card_width(available);
        let cards: Vec<AnyElement> = themes
            .themes
            .iter()
            .enumerate()
            .map(|(index, theme)| {
                let card = self.theme_card(index, theme, theme.meta.name == config.ui.theme, cx);
                div().w(card_width).child(card).into_any_element()
            })
            .collect();

        let variant = current.as_ref().map(|theme| theme.meta.variant);
        let family = current.as_ref().map(|theme| theme.meta.family.clone());
        let view = cx.entity().downgrade();
        let variants = SegmentedControl::new("settings-variant")
            .options(["Oscuro", "Claro"])
            .selected(usize::from(variant == Some(ThemeVariant::Light)))
            .on_select(move |index, _, cx| {
                let wanted = if *index == 1 {
                    ThemeVariant::Light
                } else {
                    ThemeVariant::Dark
                };
                let Some(family) = family.clone() else {
                    return;
                };
                view.update(cx, |this, cx| {
                    let name = this
                        .model
                        .read(cx)
                        .themes
                        .counterpart(&family, wanted)
                        .map(|theme| theme.meta.name.clone());
                    if let Some(name) = name {
                        this.draft.set_theme(&name);
                        this.preview(cx);
                        cx.notify();
                    }
                })
                .ok();
            });

        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Apariencia",
                "La interfaz y las terminales comparten tema. Los cambios se ven al momento \
                 y se guardan con Ctrl+S.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(metrics.spacing_sm())
                    .pb(metrics.spacing_md())
                    .children(cards),
            )
            .child(row(
                "Variante",
                Some("Cambia entre la versión clara y oscura del tema."),
                variants,
                cx,
            ))
            .child(row(
                "Fuente de la interfaz",
                None,
                SelectField::new(&self.ui_font)
                    .full_width()
                    .accessibility_label("Fuente de la interfaz"),
                cx,
            ))
            .child(row(
                "Tamaño de la interfaz",
                Some("Todo el espaciado se deriva de él."),
                slider(
                    &self.sliders.ui_size,
                    "Tamaño de la interfaz",
                    format!("{} px", config.ui.font_size),
                    cx,
                ),
                cx,
            ))
            .child(row(
                "Escala",
                Some("Aparte del DPI del monitor."),
                slider(
                    &self.sliders.ui_scale,
                    "Escala de la interfaz",
                    format!("{:.0} %", config.ui.scale * 100.0),
                    cx,
                ),
                cx,
            ))
            .into_any_element()
    }

    /// Muestra de un tema con sus colores principales.
    fn theme_card(
        &self,
        index: usize,
        theme: &Theme,
        selected: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let swatch = theme.ui;
        let name = theme.meta.name.clone();
        let label = SharedString::from(theme.meta.name.clone());
        div()
            .id(("settings-theme", index))
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .p(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(if selected { ui.accent } else { ui.border })
            .when(selected, |this| this.bg(ui.accent_soft))
            .when(!selected, |this| {
                this.hover(|this| this.bg(ui.surface_hover))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.draft.set_theme(&name);
                this.preview(cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .h(metrics.control_height_md())
                    .rounded(metrics.radius_sm())
                    .overflow_hidden()
                    .border_1()
                    .border_color(swatch.chrome_border)
                    .child(div().w(metrics.spacing_xl()).bg(swatch.chrome))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .flex_col()
                            .justify_center()
                            .gap(metrics.spacing_xxs())
                            .px(metrics.spacing_sm())
                            .bg(swatch.background)
                            .child(
                                div()
                                    .h(metrics.spacing_xs())
                                    .w(metrics.spacing_xxl() * 1.5)
                                    .rounded(metrics.radius_sm())
                                    .bg(swatch.accent),
                            )
                            .child(
                                div()
                                    .h(metrics.spacing_xs())
                                    .w(metrics.spacing_xxl())
                                    .rounded(metrics.radius_sm())
                                    .bg(swatch.text.opacity(0.6)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(metrics.spacing_xs())
                    .child(
                        div()
                            .text_size(metrics.font_size * 0.8125)
                            .when(selected, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(metrics.font_size * 0.6875)
                            .text_color(ui.subtle)
                            .child(theme.meta.variant.label()),
                    ),
            )
            .into_any_element()
    }
}
