//! Piezas que comparten las secciones del panel derecho: contadores,
//! etiquetas, botones de fila, pozo de un campo, marco de una fila, texto con
//! la coincidencia del filtro, tarjeta de confirmación y carga.

use std::ops::Range;

use axf_ui::components::{Button, ControlSize, Icon, IconButton, IconSize, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, HighlightStyle, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, point,
    relative,
};
use axf_ui::{icons, theme};

/// Ancho de las filas de la carga, para que parezcan una lista.
const SKELETON: [f32; 5] = [0.62, 0.48, 0.70, 0.55, 0.40];

/// Contador en píldora neutra.
pub(crate) fn count(value: impl ToString, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .min_w(metrics.icon_lg())
        .px(metrics.spacing_xs())
        .rounded(metrics.radius_full())
        .bg(ui.ghost_hover)
        .text_color(ui.muted)
        .text_size(metrics.palette_meta_size())
        .font_weight(FontWeight::SEMIBOLD)
        .child(value.to_string())
}

/// Etiqueta en píldora (ref de git, distro, puerto…): se recorta con «…» si
/// el contenedor la estrecha.
pub(crate) fn tag(
    label: impl Into<SharedString>,
    icon: Option<&'static str>,
    tone: Tone,
    cx: &App,
) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let (color, background) = match tone {
        Tone::Neutral => (ui.muted, ui.ghost_hover),
        tone => (tone.color(ui), tone.color(ui).opacity(0.14)),
    };
    let label = label.into();
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(metrics.spacing_xxs())
        .px(metrics.spacing_xs())
        .rounded(metrics.radius_full())
        .bg(background)
        .text_color(color)
        .text_size(metrics.palette_meta_size())
        .font_weight(FontWeight::SEMIBOLD)
        .when_some(icon, |this, icon| {
            this.child(
                div()
                    .flex_shrink_0()
                    .child(Icon::new(icon).size(IconSize::Xs).color(color)),
            )
        })
        .when(!label.is_empty(), |this| this.child(clipped().child(label)))
}

/// Texto de una línea que se recorta con «…».
pub(crate) fn clipped() -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}

/// Botón de icono de una fila o de la cabecera de una sección.
pub(crate) fn small_button(
    id: impl Into<SharedString>,
    icon: &'static str,
    tooltip: impl Into<SharedString>,
) -> IconButton {
    let tooltip = tooltip.into();
    IconButton::new(id, icon)
        .size(ControlSize::Xs)
        .icon_size(IconSize::Sm)
        .aria_label(tooltip.clone())
        .tooltip(tooltip)
}

/// Pozo de un campo de texto: hundido, con halo de acento si tiene el foco.
pub(crate) fn well(focused: bool, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(metrics.spacing_xs())
        .rounded(metrics.radius_md())
        .bg(ui.background.opacity(0.55))
        .border_1()
        .border_color(if focused { ui.accent_muted } else { ui.divider })
        .when(focused, |this| {
            this.shadow(vec![metrics.focus_glow(ui.glow)])
        })
}

/// Marco de una fila: selección en tarjeta con halo si la lista tiene el
/// foco. No deja que el clic llegue a la lista (la fila pone el foco).
pub(crate) fn row_frame(
    id: impl Into<SharedString>,
    height: Pixels,
    selected: bool,
    focused: bool,
    cx: &App,
) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .id(id.into())
        .flex()
        .items_center()
        .h(height)
        .rounded(metrics.radius_md())
        .border_1()
        .border_color(Hsla::transparent_black())
        .text_size(metrics.text_md())
        .map(|this| match (selected, focused) {
            (true, true) => this
                .bg(ui.ghost_hover)
                .border_color(ui.accent_muted)
                .shadow(vec![metrics.focus_glow(ui.glow)]),
            (true, false) => this.bg(ui.ghost_active),
            (false, _) => this.hover(move |this| this.bg(ui.ghost_hover)),
        })
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Chevron de una fila plegable, en su carril.
pub(crate) fn chevron(expanded: bool, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .flex_shrink_0()
        .justify_center()
        .w(metrics.list_indent())
        .child(
            Icon::new(if expanded {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            })
            .size(IconSize::Xs)
            .color(theme::tokens(cx).subtle),
        )
}

/// Rango (en bytes) de la coincidencia de `query` en `name`, si las
/// minúsculas conservan las posiciones.
pub(crate) fn match_range(name: &str, query: &str) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    if lower.len() != name.len() {
        return None;
    }
    let start = lower.find(query)?;
    let end = start + query.len();
    (name.is_char_boundary(start) && name.is_char_boundary(end)).then_some(start..end)
}

/// Texto con la coincidencia de `query` (ya normalizada) resaltada.
pub(crate) fn highlighted(text: impl Into<SharedString>, query: &str, cx: &App) -> StyledText {
    let text = text.into();
    let highlight = HighlightStyle {
        background_color: Some(theme::tokens(cx).warning_soft),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    let range = match_range(&text, query);
    StyledText::new(text).with_highlights(range.map(|range| (range, highlight)))
}

/// Esquina inferior izquierda de la fila `index` en coordenadas de ventana,
/// para abrir su menú con el teclado.
pub(crate) fn row_anchor(scroll: &ScrollHandle, index: usize, cx: &App) -> Option<Point<Pixels>> {
    let row = scroll.bounds_for_item(index)?;
    let list = scroll.bounds();
    let y = row.origin.y + row.size.height + scroll.offset().y;
    let y = y.clamp(list.origin.y, list.origin.y + list.size.height);
    Some(point(
        row.origin.x + theme::metrics(cx).list_indent() * 2.0,
        y,
    ))
}

/// Textos de una confirmación.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConfirmText {
    /// Pregunta.
    pub(crate) question: String,
    /// Sobre qué, en monoespaciada.
    pub(crate) subject: Option<String>,
    /// Qué consecuencias tiene.
    pub(crate) detail: String,
    /// Etiqueta del botón que la acepta.
    pub(crate) verb: &'static str,
}

/// Tarjeta roja con la pregunta y sus botones. `id` es el prefijo de los
/// ids (`ports`).
pub(crate) fn confirm_card(
    id: &str,
    text: ConfirmText,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_accept: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(metrics.spacing_sm())
        .mx(metrics.spacing_sm())
        .mb(metrics.spacing_sm())
        .p(metrics.spacing_md())
        .rounded(metrics.radius_lg())
        .border_1()
        .border_color(ui.danger.opacity(0.4))
        .bg(ui.danger_soft)
        .text_size(metrics.palette_detail_size())
        .child(
            div()
                .flex()
                .items_start()
                .gap(metrics.spacing_sm())
                .child(
                    div().flex_shrink_0().pt(metrics.spacing_xxs()).child(
                        Icon::new(icons::ALERT_TRIANGLE)
                            .size(IconSize::Sm)
                            .color(ui.danger),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_color(ui.text).child(text.question))
                        .children(text.subject.map(|subject| {
                            div().font_family(mono).text_color(ui.text).child(subject)
                        }))
                        .child(
                            div()
                                .text_size(metrics.palette_meta_size())
                                .text_color(ui.muted)
                                .child(text.detail),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(metrics.spacing_xs())
                .child(
                    Button::new(format!("{id}-cancel"), "Cancelar")
                        .ghost()
                        .small()
                        .shortcut("escape")
                        .on_click(on_cancel),
                )
                .child(
                    Button::new(format!("{id}-confirm"), text.verb)
                        .danger()
                        .small()
                        .on_click(on_accept),
                ),
        )
        .into_any_element()
}

/// Filas grises de dos líneas mientras se lee por primera vez.
pub(crate) fn skeleton(id: &'static str, label: &'static str, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let block = || div().rounded(metrics.radius_md()).bg(ui.ghost_hover);
    div()
        .id(id)
        .aria_label(label)
        .flex()
        .flex_col()
        .px(metrics.spacing_sm())
        .children(SKELETON.iter().map(|width| {
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .h(metrics.dock_row_height())
                .px(metrics.spacing_xs())
                .child(block().flex_shrink_0().size(metrics.dock_row_icon()))
                .child(block().h(metrics.icon_xs()).w(relative(*width)))
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_range_is_case_insensitive_and_char_safe() {
        assert_eq!(match_range("README.md", "read"), Some(0..4));
        assert_eq!(match_range("render.rs", "der"), Some(3..6));
        assert_eq!(match_range("main.rs", "read"), None);
        assert_eq!(match_range("main.rs", ""), None);
        // «İ» cambia de longitud al pasar a minúsculas: sin resaltado.
        assert_eq!(match_range("İndice", "ndice"), None);
    }
}
