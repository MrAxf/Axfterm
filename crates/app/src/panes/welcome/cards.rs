//! Piezas de la bienvenida: tarjeta de proyecto con la acción principal,
//! tarjetas de agentes y perfiles, orígenes del primer proyecto y píldoras.
//!
//! La elegida lleva el mismo borde y halo que la fila elegida de la paleta.

use axf_ui::components::{
    Icon, IconSize, Kbd, ProfileIcon, ProfileIconSource, ProgressBar, Tone, key_tooltip, quota_tone,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
    relative,
};
use axf_ui::{brand, icons, theme};

use super::content::{Detail, Item, Place};
use crate::right_dock::parts;

/// Opacidad del fondo y del borde de una tarjeta en reposo.
const CARD_FILL: f32 = 0.035;
const CARD_EDGE: f32 = 0.07;

/// Marco pulsable: en reposo, borde tenue; elegido, borde y halo de acento.
fn frame(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .min_w_0()
        .border_1()
        .border_color(if selected {
            ui.accent_muted
        } else {
            ui.text.opacity(CARD_EDGE)
        })
        .cursor_pointer()
        .when(selected, |this| {
            // Opaco: el halo no debe verse a través de la tarjeta.
            this.bg(ui.background.blend(ui.ghost_hover))
                .shadow(vec![metrics.focus_glow(ui.glow)])
        })
        .when(!selected, |this| {
            this.hover(move |this| this.bg(ui.ghost_hover))
        })
}

/// Insignia con un icono, teñida de `color`.
fn badge(icon: &'static str, color: Hsla, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(metrics.control_height_md())
        .rounded(metrics.radius_md())
        .bg(color.opacity(0.14))
        .border_1()
        .border_color(color.opacity(0.22))
        .child(
            ProfileIcon::new(ProfileIconSource::Svg(icon))
                .size(IconSize::Lg)
                .color(color),
        )
}

/// Agente, perfil o host: icono, nombre y una segunda línea.
pub(super) fn tile(index: usize, item: &Item, selected: bool, cx: &App) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    let fallback = match item.detail {
        Detail::Command(_) => ui.muted,
        _ => ui.accent,
    };
    let line = || {
        parts::clipped()
            .text_size(metrics.palette_meta_size())
            .text_color(ui.subtle)
    };
    let detail: Option<AnyElement> = match &item.detail {
        Detail::None => None,
        Detail::Command(text) => Some(
            line()
                .font_family(mono)
                .child(text.clone())
                .into_any_element(),
        ),
        Detail::Text(text) => Some(line().child(text.clone()).into_any_element()),
        Detail::Quota(used) => {
            let percent = (used * 100.0).round().clamp(0.0, 100.0) as u8;
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(metrics.launcher_quota_width())
                            .child(ProgressBar::new(percent).tone(quota_tone(*used))),
                    )
                    .child(line().child(format!("{percent} % usado")))
                    .into_any_element(),
            )
        }
    };
    frame(("welcome-tile", index), selected, cx)
        .gap(metrics.spacing_md())
        .min_h(metrics.welcome_tile_height())
        .pl(metrics.spacing_sm())
        .pr(metrics.spacing_md())
        .rounded(metrics.radius_lg())
        .when(!selected, |this| this.bg(ui.text.opacity(CARD_FILL)))
        .child(badge(item.icon, brand::icon_color(item.icon, fallback), cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    parts::clipped()
                        .text_size(metrics.text_md())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ui.text)
                        .child(item.label.clone()),
                )
                .children(detail),
        )
        // El nombre o el atajo pueden no verse enteros.
        .tooltip(key_tooltip(item.label.clone(), item.keys.clone()))
}

/// Origen del primer proyecto. `stacked`: una columna, con todo en fila.
pub(super) fn source(
    index: usize,
    item: &Item,
    selected: bool,
    stacked: bool,
    cx: &App,
) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let help = match &item.detail {
        Detail::Text(text) => text.clone(),
        _ => SharedString::default(),
    };
    frame(("welcome-source", index), selected, cx)
        .gap(metrics.spacing_md())
        .p(metrics.spacing_lg())
        .rounded(metrics.radius_lg())
        .when(!stacked, |this| this.flex_col().items_start())
        .when(!selected, |this| this.bg(ui.text.opacity(CARD_FILL)))
        .child(badge(item.icon, ui.accent, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(metrics.spacing_xxs())
                .child(
                    div()
                        .text_size(metrics.text_base())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui.text)
                        .child(item.label.clone()),
                )
                .child(
                    div()
                        .text_size(metrics.text_sm())
                        .text_color(ui.muted)
                        .child(help),
                ),
        )
        .children(item.keys.clone().map(Kbd::new))
}

/// Píldora: etiqueta con su tecla y, si se pide, icono.
pub(super) fn pill(
    index: usize,
    item: &Item,
    label: SharedString,
    icon: bool,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    frame(("welcome-pill", index), selected, cx)
        .gap(metrics.spacing_sm())
        .h(metrics.control_height_md())
        .px(metrics.spacing_md())
        .rounded(metrics.radius_full())
        .text_size(metrics.text_sm())
        .text_color(if selected { ui.text } else { ui.muted })
        .when(icon, |this| {
            this.child(Icon::new(item.icon).size(IconSize::Md).color(ui.muted))
        })
        .child(parts::clipped().child(label))
        .children(item.keys.clone().filter(|_| !icon).map(Kbd::new))
}

/// «Ver todos» de la cabecera de una sección.
pub(super) fn more(index: usize, item: &Item, selected: bool, cx: &App) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    frame(("welcome-more", index), selected, cx)
        .ml_auto()
        .px(metrics.spacing_sm())
        .rounded(metrics.radius_full())
        .text_size(metrics.palette_meta_size())
        .text_color(if selected { ui.text } else { ui.muted })
        .child(item.label.clone())
}

/// «Nueva terminal» con el perfil que abrirá. Elegido, el anillo va separado
/// del relleno para que se vea sobre el acento.
pub(super) fn terminal_button(
    index: usize,
    item: &Item,
    profile: Option<SharedString>,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .id(("welcome-terminal", index))
        .relative()
        .flex()
        .min_w_0()
        .p(metrics.spacing_xxs())
        .rounded(metrics.radius_lg() + metrics.spacing_xxs())
        .border_1()
        .border_color(if selected {
            ui.accent_muted
        } else {
            Hsla::transparent_black()
        })
        .when(selected, |this| {
            this.bg(ui.background)
                .shadow(vec![metrics.focus_glow(ui.glow)])
        })
        .cursor_pointer()
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .gap(metrics.spacing_sm())
                .h(metrics.welcome_button_height())
                .px(metrics.spacing_lg())
                .rounded(metrics.radius_lg())
                .bg(ui.accent)
                .hover(move |this| this.bg(ui.accent_hover))
                .text_color(ui.accent_text)
                .whitespace_nowrap()
                .child(
                    Icon::new(item.icon)
                        .size(IconSize::Md)
                        .color(ui.accent_text),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.text_md())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(item.label.clone()),
                )
                .children(profile.map(|profile| {
                    parts::clipped()
                        .text_size(metrics.palette_meta_size())
                        .opacity(0.8)
                        .child(profile)
                })),
        )
        .tooltip(key_tooltip(item.label.clone(), item.keys.clone()))
}

/// Insignia y datos del proyecto: nombre, host, ruta, rama y cambios. Con
/// `title`, este va de título y el proyecto pasa a la segunda línea.
pub(super) fn place(place: &Place, title: Option<&'static str>, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    let name = place.context.name.clone();
    let changes = match place.changes {
        0 => None,
        1 => Some("1 cambio".to_owned()),
        count => Some(format!("{count} cambios")),
    };
    div()
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .gap(metrics.spacing_md())
        .child(badge(place.icon, ui.accent, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(metrics.spacing_xxs())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_sm())
                        .min_w_0()
                        .child(
                            parts::clipped()
                                .text_size(metrics.text_base())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui.text)
                                .child(title.map_or_else(|| name.clone(), Into::into)),
                        )
                        .when(title.is_none(), |this| {
                            this.child(
                                parts::tag(
                                    place.context.host.clone(),
                                    place.context.host_icon,
                                    Tone::Neutral,
                                    cx,
                                )
                                .flex_shrink_0(),
                            )
                        })
                        .children(
                            changes.filter(|_| title.is_none()).map(|text| {
                                parts::tag(text, None, Tone::Warning, cx).flex_shrink_0()
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_sm())
                        .min_w_0()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .when(title.is_some(), |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(ui.muted)
                                    .child(format!("en {name}")),
                            )
                        })
                        .child(
                            parts::clipped()
                                .font_family(mono)
                                .child(place.context.path.clone()),
                        )
                        .children(
                            place
                                .branch
                                .clone()
                                .filter(|_| title.is_none())
                                .map(|branch| {
                                    div()
                                        .flex()
                                        .items_center()
                                        // Cede antes la ruta que la rama.
                                        .flex_shrink_0()
                                        .max_w(relative(0.4))
                                        .gap(metrics.spacing_xxs())
                                        .text_color(ui.muted)
                                        .child(
                                            div().flex_shrink_0().child(
                                                Icon::new(icons::GIT_BRANCH)
                                                    .size(IconSize::Xs)
                                                    .color(ui.muted),
                                            ),
                                        )
                                        .child(parts::clipped().child(branch))
                                }),
                        ),
                ),
        )
}
