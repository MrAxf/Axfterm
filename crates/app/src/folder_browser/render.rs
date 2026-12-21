//! Pintado del explorador: pozo redondeado con el campo de ruta, las migas
//! en píldora y la lista de subcarpetas; debajo, el aviso de error y el
//! destino que se añadiría. La cabecera y la botonera son del diálogo.

use axf_ui::components::{Button, ControlSize, Icon, IconSize, Kbd, TextField};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, Focusable as _, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, uniform_list,
};
use axf_ui::{icons, theme};

use super::{FolderBrowser, Listing, path};
use crate::actions::{FOLDER_BROWSER_CONTEXT, wsl as nav};
use crate::dialog_frame as frame;

/// Filas visibles a la vez antes de hacer scroll.
const VISIBLE_ROWS: usize = 9;

impl FolderBrowser {
    fn render_row(&self, position: usize, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let found = self.matches.get(position)?;
        let entry = self.listing.entries().get(found.index)?;
        let name = path::display_name(entry);
        let hidden = entry.starts_with('.');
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
                .w_full()
                .h(metrics.row_height())
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .pl(metrics.palette_row_padding_x())
                .pr(metrics.spacing_xs())
                .rounded(metrics.radius_md())
                .border_1()
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(ui.accent_soft).border_color(ui.accent_muted)
                })
                .when(!selected, |this| {
                    this.border_color(axf_ui::gpui::transparent_black())
                        .hover(|this| this.bg(ui.ghost_hover))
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
                        .text_color(if hidden { ui.subtle } else { ui.text })
                        .child(label),
                )
                .when(selected, |this| {
                    this.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_xxs())
                            .child(Kbd::new("tab"))
                            .child(
                                Icon::new(icons::CHEVRON_RIGHT)
                                    .size(IconSize::Xs)
                                    .color(ui.subtle),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// Migas en píldora: raíz, `~` (dentro del home) y cada segmento.
    fn render_breadcrumbs(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let crumbs = path::breadcrumbs(&self.query.dir, self.home.as_deref());
        let last = crumbs.len().saturating_sub(1);
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(metrics.spacing_xxs())
            .text_size(metrics.palette_detail_size());
        for (index, (label, target)) in crumbs.into_iter().enumerate() {
            if index > 0 {
                row = row.child(
                    Icon::new(icons::CHEVRON_RIGHT)
                        .size(IconSize::Xs)
                        .color(ui.subtle),
                );
            }
            let current = index == last;
            row = row.child(
                div()
                    .id(("folder-crumb", index))
                    .h(metrics.control_height_xs())
                    .flex()
                    .items_center()
                    .px(metrics.spacing_sm())
                    .rounded(metrics.radius_full())
                    .text_color(if current { ui.text } else { ui.muted })
                    .when(current, |this| {
                        this.bg(ui.ghost_hover).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!current, |this| {
                        this.cursor_pointer()
                            .hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.navigate(&target, window, cx);
                            }))
                    })
                    .child(label),
            );
        }
        row.into_any_element()
    }

    /// Estado centrado de la lista: icono en un círculo, título y detalle.
    fn placeholder(
        &self,
        icon: &'static str,
        title: String,
        detail: Option<String>,
        color: Option<Hsla>,
        cx: &Context<'_, Self>,
    ) -> axf_ui::gpui::Div {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let tone = color.unwrap_or(ui.muted);
        let ring = color.map_or(ui.ghost_hover, |color| color.opacity(0.13));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_xl())
            .text_center()
            .child(
                div()
                    .size(metrics.control_height_md() * 1.25)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(metrics.radius_full())
                    .bg(ring)
                    .child(
                        Icon::new(icon)
                            .size(IconSize::Lg)
                            .color(tone)
                            .spin(icon == icons::LOADER),
                    ),
            )
            .child(
                div()
                    .max_w_full()
                    .text_size(metrics.palette_detail_size())
                    .text_color(tone)
                    .child(title),
            )
            .when_some(detail, |this, detail| {
                this.child(
                    div()
                        .max_w_full()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(detail),
                )
            })
    }

    fn render_list(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rows_height = metrics.row_height() * VISIBLE_ROWS as f32;
        let detail = |text: &str| Some(text.to_owned());
        let body = match &self.listing {
            Listing::Idle => self
                .placeholder(
                    icons::LOADER,
                    self.texts.starting.to_owned(),
                    self.texts.starting_detail.map(str::to_owned),
                    None,
                    cx,
                )
                .into_any_element(),
            Listing::Unavailable(error) => self
                .placeholder(
                    icons::ALERT_CIRCLE,
                    self.texts.unavailable.to_owned(),
                    detail(error),
                    Some(ui.danger),
                    cx,
                )
                .child(
                    Button::new("folder-retry", "Reintentar")
                        .secondary()
                        .size(ControlSize::Xs)
                        .icon(icons::RESTART)
                        .on_click(cx.listener(|this, _, window, cx| this.retry(window, cx))),
                )
                .into_any_element(),
            Listing::Loading(_) => self
                .placeholder(icons::LOADER, "Leyendo carpetas…".into(), None, None, cx)
                .into_any_element(),
            Listing::Failed(dir, error) => self
                .placeholder(
                    icons::ALERT_CIRCLE,
                    format!(
                        "No se puede leer {}",
                        path::display(dir, self.home.as_deref())
                    ),
                    detail(error),
                    Some(ui.danger),
                    cx,
                )
                .into_any_element(),
            Listing::Ready(..) if self.matches.is_empty() => if self.query.filter.is_empty() {
                self.placeholder(
                    icons::FOLDER,
                    "Sin subcarpetas".into(),
                    detail("Enter añade esta carpeta"),
                    None,
                    cx,
                )
            } else {
                self.placeholder(
                    icons::SEARCH,
                    format!(
                        "Ninguna subcarpeta coincide con «{}»",
                        path::display_name(&self.query.filter)
                    ),
                    detail("Enter añade la ruta tal como está escrita"),
                    None,
                    cx,
                )
            }
            .into_any_element(),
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
            .size_full()
            .into_any_element(),
        };
        div().h(rows_height).child(body).into_any_element()
    }

    /// Campo de ruta: tarjeta propia con halo de acento al enfocarse.
    fn render_field(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .pr(metrics.spacing_sm())
            .rounded(metrics.radius_md())
            .bg(ui.surface_raised)
            .border_1()
            .border_color(if focused { ui.accent_muted } else { ui.border })
            .when(focused, |this| {
                this.shadow(vec![metrics.focus_glow(ui.glow)])
            })
            .font_family(mono)
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(self.input.clone())
                        .size(ControlSize::Md)
                        .prefix_icon(icons::FOLDER)
                        .borderless()
                        .aria_label(self.texts.field_label)
                        .full_width(),
                ),
            )
            .child(Kbd::new("alt+↑"))
            .into_any_element()
    }

    /// «Se añadirá `~/x` como x», o un hueco del mismo alto mientras conecta.
    fn render_target(&self, cx: &Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_lg())
            .pt(metrics.spacing_md())
            .min_w_0()
            .text_size(metrics.palette_detail_size())
            .text_color(ui.muted)
            .when(!self.is_ready(), |this| this.opacity(0.))
            .child(div().flex_shrink_0().child("Se añadirá"))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .px(metrics.spacing_sm())
                    .py(metrics.spacing_xxs())
                    .rounded(metrics.radius_sm())
                    .bg(ui.ghost_hover)
                    .font_family(mono)
                    .text_color(ui.text)
                    .child(self.target_display()),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(metrics.spacing_xs())
                    .text_color(ui.subtle)
                    .child("como")
                    .child(
                        div()
                            .text_color(ui.muted)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.target_name()),
                    ),
            )
            .into_any_element()
    }
}

impl Render for FolderBrowser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let ready = self.is_ready();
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
                    .mx(metrics.spacing_md())
                    .p(metrics.spacing_sm())
                    .rounded(metrics.radius_lg())
                    .bg(ui.background.opacity(0.55))
                    .border_1()
                    .border_color(ui.divider)
                    .child(self.render_field(window, cx))
                    .child(
                        div()
                            .min_h(metrics.control_height_xs() + metrics.spacing_md())
                            .px(metrics.spacing_xs())
                            .pt(metrics.spacing_sm())
                            .pb(metrics.spacing_xs())
                            .when(ready, |this| this.child(self.render_breadcrumbs(cx))),
                    )
                    .child(self.render_list(cx)),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(frame::alert(icons::ALERT_CIRCLE, ui.danger, error, cx))
            })
            .child(self.render_target(cx))
    }
}
