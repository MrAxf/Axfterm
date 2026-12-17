//! Barra de título en tres zonas:
//!
//! - Izquierda: controles de ventana del lado izquierdo (semáforos de macOS,
//!   Linux configurado así), logo y nombre de la app.
//! - Centro: «proyecto / terminal» (solo el proyecto si no hay terminal);
//!   arrastra la ventana.
//! - Derecha: los controles de ventana.
//!
//! Sin botones de la app: la paleta y el toggle de la sidebar viven en su
//! primera línea (o en su raíl si está plegada); el panel derecho, sus
//! secciones y los ajustes, en el raíl derecho.

mod window_controls;

use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    WindowControlArea, div, svg,
};
use axf_ui::icons;
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};

use crate::keymap::ActiveKeymap;
use window_controls::Side;

/// Datos que pinta la barra.
#[derive(Debug)]
pub(crate) struct TitlebarState {
    /// Proyecto actual y su terminal enfocada, si tiene.
    pub(crate) context: Option<(String, Option<String>)>,
}

/// Pinta la barra.
pub(crate) fn render(data: TitlebarState, window: &Window, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .h(metrics.titlebar_height())
        .bg(ui.chrome)
        .child(left(metrics, ui, window, cx))
        .child(center(data.context, metrics, ui))
        .child(right(metrics, ui, window, cx))
        .into_any_element()
}

/// Primer atajo del comando, si lo tiene.
pub(crate) fn shortcut(command: &str, cx: &App) -> Option<String> {
    cx.try_global::<ActiveKeymap>()
        .and_then(|keymap| keymap.0.display_for(command))
        .and_then(|keys| keys.split(" · ").next().map(str::to_owned))
}

/// Tooltip con el primer atajo del comando, si lo tiene.
pub(crate) fn tooltip(label: &str, command: &str, cx: &App) -> String {
    match shortcut(command, cx) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    }
}

fn left(metrics: UiMetrics, ui: UiTokens, window: &Window, cx: &App) -> AnyElement {
    let controls = window_controls::render(Side::Left, metrics, ui, window, cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .when(controls.is_none(), |this| {
            this.pl(metrics.titlebar_padding())
        })
        .pr(metrics.titlebar_padding())
        .gap(metrics.titlebar_gap())
        .children(controls)
        .child(
            svg()
                .path(icons::AXFTERM)
                .flex_shrink_0()
                .size(metrics.titlebar_icon())
                .text_color(ui.accent),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(metrics.titlebar_font_size())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.text)
                .child("Axfterm"),
        )
        .into_any_element()
}

fn center(
    context: Option<(String, Option<String>)>,
    metrics: UiMetrics,
    ui: UiTokens,
) -> AnyElement {
    let title = context.map(|(project, terminal)| {
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .max_w(metrics.titlebar_title_max())
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(metrics.titlebar_font_size())
            .child(div().flex_shrink_0().text_color(ui.subtle).child(project))
            .when_some(terminal, |this, terminal| {
                this.child(div().flex_shrink_0().text_color(ui.subtle).child("/"))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(ui.muted)
                            .child(terminal),
                    )
            })
    });
    drag_area("title-drag-center")
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_center()
        .px(metrics.titlebar_padding())
        .children(title)
        .into_any_element()
}

fn right(metrics: UiMetrics, ui: UiTokens, window: &Window, cx: &App) -> AnyElement {
    let controls = window_controls::render(Side::Right, metrics, ui, window, cx);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .when(controls.is_none(), |this| {
            this.pr(metrics.titlebar_padding())
        })
        .children(controls)
        .into_any_element()
}

/// Zona que arrastra la ventana. En Windows la gestiona el SO por
/// `WindowControlArea`; en macOS y Linux la app es dueña del arrastre.
fn drag_area(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            axf_ui::gpui::base::GlobalState::suppress_text_selection(cx);
            if !cfg!(windows) {
                window.start_window_move();
            }
        })
        .when(!cfg!(windows), |this| {
            this.on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
        })
}
