//! Pintado de la paleta: campo en un pozo con halo, píldoras de ámbito,
//! filas con la elegida en tarjeta y pie con lo que hará `enter`.

use axf_ui::components::{
    ControlSize, Icon, IconSize, Kbd, ProfileIcon, ProfileIconSource, SectionHeader, StatusPill,
    SurfaceExt as _, TextField,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, Focusable as _, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseMoveEvent, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div,
};
use axf_ui::{brand, icons, theme};

use super::Palette;
use super::items::{Item, Kind, highlight_ranges};
use crate::actions::{PALETTE_CONTEXT, palette as nav};
use crate::dialog_frame;

impl Palette {
    /// Campo en un pozo redondeado: lupa, ámbito activo como píldora y `esc`.
    fn render_field(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .pl(metrics.spacing_md())
            .pr(metrics.spacing_sm())
            .rounded(metrics.radius_lg())
            .bg(ui.background.opacity(0.55))
            .border_1()
            .border_color(if focused { ui.accent_muted } else { ui.divider })
            .when(focused, |this| {
                this.shadow(vec![metrics.focus_glow(ui.glow)])
            })
            .child(Icon::new(icons::SEARCH).size(IconSize::Md).color(ui.muted))
            .when_some(self.scope, |this, kind| {
                this.child(self.render_scope_chip(kind, cx))
            })
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(self.input.clone())
                        .size(ControlSize::Md)
                        .borderless()
                        .aria_label("Buscar en la paleta")
                        .full_width(),
                ),
            )
            .child(Kbd::new("esc"))
            .into_any_element()
    }

    /// Ámbito activo dentro del campo, con ✕ para quitarlo.
    fn render_scope_chip(&self, kind: Kind, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_xs())
            .pl(metrics.spacing_sm())
            .pr(metrics.spacing_xxs())
            .rounded(metrics.radius_full())
            .bg(ui.accent_soft)
            .border_1()
            .border_color(ui.accent_muted)
            .text_size(metrics.palette_detail_size())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ui.text)
            .child(
                div()
                    .font_family(mono)
                    .text_color(ui.accent)
                    .child(kind.prefix().to_string()),
            )
            .child(kind.label())
            .child(
                div()
                    .id("palette-scope-clear")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(metrics.control_icon_xs() * 1.25)
                    .rounded(metrics.radius_full())
                    .cursor_pointer()
                    .hover(|this| this.bg(ui.ghost_hover))
                    .tooltip(axf_ui::components::text_tooltip("Quitar el ámbito · Esc"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.set_scope(None, window, cx);
                    }))
                    .child(Icon::new(icons::CLOSE).size(IconSize::Xs).color(ui.muted)),
            )
            .into_any_element()
    }

    /// Píldoras de ámbito con su contador y la pista de `tab`.
    fn render_scopes(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let scopes = std::iter::once(None).chain(Kind::ALL.into_iter().map(Some));
        let pills: Vec<AnyElement> = scopes
            .enumerate()
            .map(|(index, scope)| self.render_scope_pill(index, scope, cx))
            .collect();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(metrics.spacing_xs())
            .children(pills)
            .child(
                div()
                    .ml_auto()
                    .child(dialog_frame::key_hint("tab", "ámbito", cx)),
            )
            .into_any_element()
    }

    fn render_scope_pill(
        &self,
        index: usize,
        scope: Option<Kind>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let on = self.scope == scope;
        let count = self.count(scope);
        div()
            .id(("palette-scope", index))
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_xs())
            .px(metrics.spacing_sm())
            .rounded(metrics.radius_full())
            .border_1()
            .border_color(if on { ui.accent_muted } else { ui.divider })
            .when(on, |this| {
                this.bg(ui.accent_soft).font_weight(FontWeight::SEMIBOLD)
            })
            .when(!on && count == 0, |this| this.opacity(0.5))
            .text_size(metrics.palette_meta_size())
            .text_color(if on { ui.text } else { ui.muted })
            .cursor_pointer()
            .hover(move |this| {
                this.bg(if on { ui.accent_soft } else { ui.ghost_hover })
                    .text_color(ui.text)
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_scope(scope, window, cx);
            }))
            .when_some(scope, |this, kind| {
                this.child(
                    div()
                        .font_family(mono)
                        .text_color(if on { ui.accent } else { ui.subtle })
                        .child(kind.prefix().to_string()),
                )
            })
            .child(scope.map_or("Todo", Kind::label))
            .child(div().text_color(ui.subtle).child(count.to_string()))
            .into_any_element()
    }

    /// Cabecera de sección: nombre, total y «Ver todas» si está recortada.
    fn render_section(&self, kind: Kind, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let total = self.count(Some(kind));
        let truncated = total > kind.group_limit();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .pt(metrics.spacing_sm())
            .pb(metrics.spacing_xxs())
            .child(SectionHeader::new(kind.label()))
            .child(
                div()
                    .text_size(metrics.palette_meta_size())
                    .text_color(ui.subtle)
                    .child(total.to_string()),
            )
            .when(truncated, |this| {
                this.child(
                    div()
                        .id(("palette-more", kind.prefix() as usize))
                        .ml_auto()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .px(metrics.spacing_xs())
                        .rounded(metrics.radius_sm())
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .cursor_pointer()
                        .hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.set_scope(Some(kind), window, cx);
                        }))
                        .child("Ver todas")
                        .child(Kbd::new(kind.prefix().to_string())),
                )
            })
            .into_any_element()
    }

    fn render_row(
        &self,
        position: usize,
        item: &Item,
        highlights: &[usize],
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let selected = position == self.selected;
        let icon_color = brand::icon_color(item.icon, if selected { ui.accent } else { ui.muted });
        let highlight = HighlightStyle {
            color: Some(ui.accent),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let label = StyledText::new(item.label.clone()).with_highlights(
            highlight_ranges(&item.label, highlights)
                .into_iter()
                .map(move |range| (range, highlight)),
        );
        // El punto de estado se recorta contra el fondo de la fila.
        let row_bg = if selected {
            ui.surface_raised.blend(ui.ghost_hover)
        } else {
            ui.surface_raised
        };
        let tile = div()
            .relative()
            .flex_shrink_0()
            .size(metrics.control_height_sm())
            .flex()
            .items_center()
            .justify_center()
            .rounded(metrics.radius_md())
            .bg(if selected {
                ui.accent_soft
            } else {
                ui.ghost_hover
            })
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(item.icon))
                    .size(IconSize::Md)
                    .color(icon_color),
            )
            .when_some(item.status, |this, status| {
                let dot = metrics.spacing_sm();
                this.child(
                    div()
                        .absolute()
                        .right(-metrics.spacing_xxs())
                        .bottom(-metrics.spacing_xxs())
                        .size(dot + metrics.hairline() * 4.0)
                        .rounded(metrics.radius_full())
                        .border_2()
                        .border_color(row_bg)
                        .bg(status.color(ui)),
                )
            });
        div()
            .id(("palette-item", position))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_md())
            .pl(metrics.spacing_xs())
            .pr(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(if selected {
                ui.accent_muted
            } else {
                Hsla::transparent_black()
            })
            .cursor_pointer()
            .when(selected, |this| {
                this.bg(ui.ghost_hover)
                    .shadow(vec![metrics.focus_glow(ui.glow)])
            })
            // El ratón mueve la selección: una sola fila resaltada.
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                this.select(position, cx);
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.select(position, cx);
                this.accept(cx);
            }))
            .child(tile)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_baseline()
                    .gap(metrics.spacing_sm())
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(metrics.palette_label_size())
                            .text_color(ui.text)
                            .child(label),
                    )
                    .when_some(item.detail.clone(), |this, detail| {
                        this.child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.subtle)
                                .when(item.mono, |this| this.font_family(mono))
                                .child(detail),
                        )
                    }),
            )
            .child(self.render_meta(item, selected, cx))
            .into_any_element()
    }

    /// Lado derecho de una fila: estado, «Actual», muestras, tipo y atajos.
    fn render_meta(&self, item: &Item, selected: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let badge = |label: &'static str, bg: Hsla, fg: Hsla| {
            div()
                .flex_shrink_0()
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_full())
                .bg(bg)
                .text_size(metrics.palette_meta_size())
                .text_color(fg)
                .child(label)
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .when_some(
                item.status.filter(|_| item.kind == Kind::Terminal),
                |this, status| this.child(StatusPill::new(status)),
            )
            .when(item.current, |this| {
                this.child(badge("Actual", ui.accent_soft, ui.accent))
            })
            .when_some(item.swatches, |this, swatches| {
                this.child(swatch_chip(swatches, cx))
            })
            .when(!self.grouped && self.scope.is_none(), |this| {
                this.child(badge(item.kind.tag(), ui.ghost_hover, ui.subtle))
            })
            .when_some(item.keys.clone(), |this, keys| this.child(Kbd::new(keys)))
            .when(selected, |this| this.child(Kbd::new("enter")))
            .into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let elsewhere = self.scope.is_some() && self.count(None) > 0;
        let title: SharedString = match (self.query.is_empty(), self.scope) {
            (true, _) => "Nada que mostrar".into(),
            (false, None) => format!("Sin resultados para «{}»", self.query).into(),
            (false, Some(kind)) => format!(
                "Sin resultados para «{}» en {}",
                self.query,
                kind.label().to_lowercase()
            )
            .into(),
        };
        let help: SharedString = if elsewhere {
            format!(
                "Hay {} en otros ámbitos · Esc busca en todo",
                self.count(None)
            )
            .into()
        } else {
            "Prueba con otro término o pulsa Esc para cerrar.".into()
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(metrics.spacing_sm())
            .p(metrics.spacing_xl())
            .child(
                div()
                    .size(metrics.control_height_md() * 1.2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(metrics.radius_full())
                    .bg(ui.ghost_hover)
                    .child(Icon::new(icons::SEARCH).size(IconSize::Lg).color(ui.subtle)),
            )
            .child(
                div()
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.text)
                    .child(title),
            )
            .child(
                div()
                    .text_size(metrics.palette_meta_size())
                    .text_color(ui.subtle)
                    .child(help),
            )
            .into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let escape = if self.scope.is_some() {
            "quitar ámbito"
        } else {
            "cerrar"
        };
        let outcome = self.selected_item().map(|item| item.outcome.clone());
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_md())
            .px(metrics.spacing_lg())
            .pt(metrics.spacing_xs())
            .pb(metrics.spacing_md())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_md())
                    .child(dialog_frame::key_hint("↑↓", "navegar", cx))
                    .child(dialog_frame::key_hint("enter", "abrir", cx))
                    .child(dialog_frame::key_hint("esc", escape, cx)),
            )
            .when_some(outcome, |this, outcome| {
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.muted)
                        .child(outcome),
                )
            })
            .into_any_element()
    }
}

/// Fondo, texto y acento de un tema en círculos solapados.
fn swatch_chip(colors: [Hsla; 3], cx: &Context<'_, Palette>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let size = metrics.spacing_md();
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .p(metrics.hairline() * 2.0)
        .rounded(metrics.radius_full())
        .border_1()
        .border_color(ui.divider)
        .children(colors.into_iter().enumerate().map(|(index, color)| {
            div()
                .size(size)
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(ui.surface_raised)
                .bg(color)
                .when(index > 0, |this| this.ml(-size * 0.3))
        }))
        .into_any_element()
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let entries: Vec<(usize, Item, Vec<usize>)> = self
            .visible
            .iter()
            .enumerate()
            .filter_map(|(position, visible)| {
                Some((
                    position,
                    self.items.get(visible.index)?.clone(),
                    visible.highlights.clone(),
                ))
            })
            .collect();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(entries.len() + 5);
        let mut last_kind = None;
        for (position, item, highlights) in &entries {
            if self.grouped && last_kind != Some(item.kind) {
                rows.push(self.render_section(item.kind, cx));
                last_kind = Some(item.kind);
            }
            rows.push(self.render_row(*position, item, highlights, cx));
        }
        let empty = entries.is_empty().then(|| self.render_empty(cx));
        let max_height = metrics.palette_list_max_height(window.viewport_size().height, true);
        let field = self.render_field(window, cx);
        let scopes = self.render_scopes(cx);
        let footer = self.render_footer(cx);
        div()
            .key_context(PALETTE_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.step(-1, cx)))
            .on_action(
                cx.listener(|this, _: &nav::NextScope, window, cx| this.cycle_scope(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::PreviousScope, window, cx| {
                this.cycle_scope(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Accept, _, cx| this.accept(cx)))
            .on_action(cx.listener(|this, _: &nav::Cancel, window, cx| this.cancel(window, cx)))
            // Borrar con el campo vacío quita el ámbito: antes que el campo,
            // que no haría nada con la tecla.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key == "backspace"
                    && !keystroke.modifiers.modified()
                    && this.scope.is_some()
                    && this.input.read(cx).value().is_empty()
                {
                    this.set_scope(None, window, cx);
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .w(metrics.palette_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .child(field)
                    .child(scopes),
            )
            .child(
                div()
                    .id("palette-list")
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .max_h(max_height)
                    .mt(metrics.spacing_xs())
                    // Aire para el halo de la fila elegida.
                    .px(metrics.spacing_sm())
                    .py(metrics.spacing_xs())
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .children(empty),
            )
            .child(footer)
    }
}
