//! Marca de la bienvenida: logotipo SVG sobre un halo de acento y una banda
//! de fondo en degradado.
//!
//! GPUI no tiene gradientes radiales ni desenfoque, así que el halo es la
//! sombra difuminada de una pastilla transparente detrás del logotipo.

use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, BoxShadow, Div, FontWeight, IntoElement, ParentElement as _, Pixels,
    Styled as _, div, linear_color_stop, linear_gradient, point, px, svg,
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
        .bg(linear_gradient(
            180.0,
            linear_color_stop(ui.accent_soft, 0.0),
            linear_color_stop(ui.accent_soft.opacity(0.0), 1.0),
        ))
        .into_any_element()
}

/// Logotipo «AXFTERM_» con el cursor en el color de acento. Ocupa su ancho
/// natural o el disponible si es menor, sin deformarse.
fn logo(width: Pixels, cx: &App) -> impl IntoElement {
    let ui = theme::tokens(cx);
    div()
        .relative()
        .w_full()
        .max_w(width)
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

/// Logotipo con su halo. La `first` vez va más grande y con la invitación a
/// añadir un proyecto.
pub(super) fn hero(first: bool, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let width = metrics.welcome_logo_width(first);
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
        .gap(metrics.spacing_sm())
        .child(
            div()
                .flex()
                .justify_center()
                .w_full()
                .max_w(width + metrics.spacing_xl() * 2.0)
                .px(metrics.spacing_xl())
                .py(metrics.spacing_md())
                .rounded(metrics.radius_full())
                .shadow(halos)
                .child(logo(width, cx)),
        )
        .when(first, |this| {
            this.child(
                div()
                    .mt(metrics.spacing_lg())
                    .text_size(metrics.text_display())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .text_color(ui.text)
                    .child("Añade tu primer proyecto"),
            )
            .child(
                div()
                    .max_w(metrics.prose_width())
                    .text_size(metrics.text_md())
                    .text_center()
                    .text_color(ui.muted)
                    .child(
                        "Un proyecto es una carpeta. Axfterm agrupa sus terminales y te \
                         avisa cuando un agente te espera.",
                    ),
            )
        })
}
