//! Pintado del explorador: campo de ruta, migas, lista de subcarpetas y
//! error. La cabecera y la botonera son del diálogo que lo contiene.

use axf_ui::components::{Button, ControlSize, Icon, IconSize, Kbd, TextField};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, FontWeight, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    StyledText, Window, div, uniform_list,
};
use axf_ui::{icons, theme};

use super::{FolderBrowser, Listing, path};
use crate::actions::{FOLDER_BROWSER_CONTEXT, wsl as nav};

/// Filas visibles a la vez antes de hacer scroll.
const VISIBLE_ROWS: usize = 10;

impl FolderBrowser {
    fn render_row(&self, position: usize, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let found = self.matches.get(position)?;
        let name = path::display_name(self.listing.entries().get(found.index)?);
        let selected = position == self.selected;
        let highlight = HighlightStyle {
            color: Some(ui.accent),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let ranges = (!found.range.is_empty() && name.is_char_boundary(found.range.end))
            .then(|| (found.range.clone(), highlight));
        let label = StyledText::new(name).with_highlights(ranges);
        Some(
            div()
                .id(("folder-dir", position))
                .h(metrics.row_height())
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .px(metrics.palette_row_padding_x())
                .rounded(metrics.radius_md())
                .cursor_pointer()
                .when(selected, |this| this.bg(ui.accent_soft))
                .when(!selected, |this| {
                    this.hover(|this| this.bg(ui.surface_hover))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.selected = position;
                    this.descend(window, cx);
                }))
                .child(
                    Icon::new(if selected {
                        icons::FOLDER_OPEN
                    } else {
                        icons::FOLDER
                    })
                    .size(IconSize::Sm)
                    .color(if selected { ui.accent } else { ui.muted }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.palette_label_size() * 0.9375)
                        .text_color(ui.text)
                        .child(label),
                )
                .when(selected, |this| {
                    this.child(
                        Icon::new(icons::CHEVRON_RIGHT)
                            .size(IconSize::Xs)
                            .color(ui.subtle),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_breadcrumbs(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let crumbs = path::breadcrumbs(&self.query.dir);
        let last = crumbs.len().saturating_sub(1);
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(metrics.spacing_xxs())
            .text_size(metrics.palette_detail_size());
        for (index, (label, target)) in crumbs.into_iter().enumerate() {
            if index > 1 {
                row = row.child(div().text_color(ui.subtle).child("/"));
            }
            let current = index == last;
            row = row.child(
                div()
                    .id(("folder-crumb", index))
                    .px(metrics.spacing_xs())
                    .rounded(metrics.radius_sm())
                    .text_color(if current { ui.text } else { ui.muted })
                    .when(current, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .when(!current, |this| {
                        this.cursor_pointer()
                            .hover(|this| this.bg(ui.surface_hover).text_color(ui.text))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.navigate(&target, window, cx);
                            }))
                    })
                    .child(label),
            );
        }
        row.into_any_element()
    }

    fn render_list(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rows_height = metrics.row_height() * VISIBLE_ROWS as f32;
        let placeholder = |icon: &'static str, text: String, color| {
            div()
                .h(rows_height)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(metrics.spacing_xs())
                .child(Icon::new(icon).size(IconSize::Lg).color(color))
                .child(
                    div()
                        .max_w_full()
                        .px(metrics.spacing_md())
                        .text_center()
                        .text_size(metrics.palette_detail_size())
                        .text_color(color)
                        .child(text),
                )
        };
        match &self.listing {
            Listing::Idle => placeholder(icons::LOADER, self.texts.starting.to_owned(), ui.muted)
                .into_any_element(),
            Listing::Unavailable(error) => {
                placeholder(icons::ALERT_CIRCLE, error.clone(), ui.danger)
                    .child(
                        Button::new("folder-retry", "Reintentar")
                            .secondary()
                            .size(ControlSize::Sm)
                            .icon(icons::RESTART)
                            .on_click(cx.listener(|this, _, window, cx| this.retry(window, cx))),
                    )
                    .into_any_element()
            }
            Listing::Loading(_) => {
                placeholder(icons::LOADER, "Leyendo carpetas…".into(), ui.muted).into_any_element()
            }
            Listing::Failed(_, error) => {
                placeholder(icons::ALERT_CIRCLE, error.clone(), ui.danger).into_any_element()
            }
            Listing::Ready(..) if self.matches.is_empty() => {
                let text = if self.query.filter.is_empty() {
                    "Sin subcarpetas. Enter añade esta carpeta.".to_owned()
                } else {
                    format!(
                        "Ninguna subcarpeta coincide con «{}»",
                        path::display_name(&self.query.filter)
                    )
                };
                placeholder(icons::FOLDER, text, ui.muted).into_any_element()
            }
            Listing::Ready(..) => uniform_list(
                "folder-dirs",
                self.matches.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|position| this.render_row(position, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .h(rows_height)
            .into_any_element(),
        }
    }
}

/// Atajo con su descripción, para la botonera.
pub(crate) fn key_hint<V>(
    keys: &'static str,
    label: &'static str,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .child(Kbd::new(keys))
        .child(
            div()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.subtle)
                .child(label),
        )
        .into_any_element()
}

impl Render for FolderBrowser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        div()
            .key_context(FOLDER_BROWSER_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Descend, window, cx| this.descend(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Ascend, window, cx| this.ascend(window, cx)))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .px(metrics.spacing_xs())
                    .pb(metrics.spacing_xs())
                    .border_b_1()
                    .border_color(divider)
                    .child(
                        TextField::new(self.input.clone())
                            .size(ControlSize::Md)
                            .prefix_icon(icons::FOLDER)
                            .borderless()
                            .aria_label(self.texts.field_label)
                            .full_width(),
                    )
                    .when(self.is_ready(), |this| {
                        this.child(
                            div()
                                .px(metrics.spacing_sm())
                                .child(self.render_breadcrumbs(cx)),
                        )
                    }),
            )
            .child(div().p(metrics.spacing_xs()).child(self.render_list(cx)))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .px(metrics.spacing_md())
                        .pb(metrics.spacing_sm())
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.danger)
                        .child(
                            Icon::new(icons::ALERT_CIRCLE)
                                .size(IconSize::Sm)
                                .color(ui.danger),
                        )
                        .child(error),
                )
            })
    }
}
