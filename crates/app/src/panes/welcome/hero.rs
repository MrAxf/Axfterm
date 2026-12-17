//! Cabecera de la bienvenida: logotipo SVG sobre un halo de acento y una banda
//! de fondo en degradado.
//!
//! GPUI no tiene gradientes radiales ni desenfoque, así que el halo es la
//! sombra difuminada de una pastilla transparente detrás del logotipo.

use axf_ui::gpui::{
    AnyElement, App, BoxShadow, FontWeight, IntoElement, ParentElement as _, Pixels, Styled as _,
    div, linear_color_stop, linear_gradient, point, px, svg,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};

/// Opacidad del acento en el núcleo y el aura del halo.
const HALO_CORE: f32 = 0.16;
const HALO_AURA: f32 = 0.12;

/// Banda en degradado (acento → transparente) bajo la cabecera.
pub(super) fn backdrop(cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(metrics.welcome_backdrop_height())
        .rounded_t(metrics.radius_lg())
        .bg(linear_gradient(
            180.0,
            linear_color_stop(ui.accent_soft, 0.0),
            linear_color_stop(ui.accent_soft.opacity(0.0), 1.0),
        ))
        .into_any_element()
}

/// Logotipo «AXFTERM_» con el cursor en el color de acento. Ocupa su ancho
/// natural o el disponible si es menor, sin deformarse.
fn logo(cx: &App) -> impl IntoElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .relative()
        .w_full()
        .max_w(metrics.welcome_logo_width())
        .aspect_ratio(UiMetrics::WELCOME_LOGO_ASPECT)
        .child(
            svg()
                .path(icons::AXFTERM_WORDMARK)
                .size_full()
                .text_color(ui.text),
        )
        .child(
            svg()
                .path(icons::AXFTERM_CURSOR)
                .absolute()
                .inset_0()
                .size_full()
                .text_color(ui.accent),
        )
}

/// Pastilla con el tipo de app y la versión.
fn chip(cx: &App) -> impl IntoElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .px(metrics.spacing_sm())
        .py(metrics.spacing_xxs())
        .rounded(metrics.radius_full())
        .bg(ui.accent_soft)
        .border_1()
        .border_color(ui.accent_muted)
        .text_size(metrics.text_xs())
        .font_weight(FontWeight::MEDIUM)
        .text_color(ui.accent)
        .child(
            div()
                .size(metrics.spacing_xs())
                .rounded(metrics.radius_full())
                .bg(ui.accent),
        )
        .child(concat!("Terminal workspace · v", env!("CARGO_PKG_VERSION")))
}

/// Cabecera completa: halo, logotipo y el proyecto en el que se abrirán las
/// terminales (o el lema si no hay ninguno).
pub(super) fn hero(project: Option<String>, cx: &App) -> impl IntoElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    // Dos capas: un núcleo más intenso y un aura amplia y tenue.
    let halo = |alpha: f32, blur: Pixels| BoxShadow {
        color: ui.accent.opacity(alpha),
        offset: point(px(0.0), px(0.0)),
        blur_radius: blur,
        spread_radius: px(0.0),
        inset: false,
    };
    let halos = vec![
        halo(HALO_CORE, metrics.welcome_halo_blur() * 0.5),
        halo(HALO_AURA, metrics.welcome_halo_blur()),
    ];
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics.spacing_lg())
        .pb(metrics.spacing_md())
        .child(chip(cx))
        .child(
            div()
                .flex()
                .justify_center()
                .w_full()
                .max_w(metrics.welcome_logo_width() + metrics.spacing_xl() * 2.0)
                .px(metrics.spacing_xl())
                .py(metrics.spacing_lg())
                .rounded(metrics.radius_full())
                .shadow(halos)
                .child(logo(cx)),
        )
        .child(
            div()
                .text_size(metrics.text_base())
                .text_center()
                .text_color(ui.muted)
                .child(match project {
                    Some(name) => format!("«{name}» aún no tiene terminales abiertas."),
                    None => "Tus terminales por proyecto, con tus agentes a la vista.".to_owned(),
                }),
        )
}
