//! Filtro de texto y alcance («Proyecto» o «Todos») de las secciones que
//! muestran una lista ya leída: Contenedores y Puertos. Filtra en memoria.
//!
//! El campo queda fuera del contexto de teclado de la lista, para que
//! `espacio`, `enter` o `ctrl-c` sean suyos.

use axf_ui::components::{ControlSize, Icon, IconSize, TextField, text_tooltip};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use axf_ui::{icons, theme};

use super::parts;

/// Ancho del panel, en unidades de fuente, desde el que el campo y el
/// alcance caben en una línea.
const ONE_LINE_UNITS: f32 = 26.0;

/// Texto del filtro de una sección.
#[derive(Default)]
pub(crate) struct ListFilter {
    /// Campo (se crea al primer pintado: necesita la ventana).
    input: Option<Entity<InputState>>,
    query: String,
    /// El campo aún enseña un texto que ya no filtra.
    stale: bool,
    _subscription: Option<Subscription>,
}

impl ListFilter {
    /// Consulta normalizada; vacía si no hay filtro.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Olvida la consulta (cambio de proyecto); el campo se vacía al pintar.
    pub(crate) fn reset(&mut self) {
        self.query.clear();
        self.stale = true;
    }
}

/// Sección con filtro.
pub(crate) trait FilterHost: Sized + 'static {
    /// Prefijo de los ids de sus elementos.
    const ID: &'static str;
    /// Texto del campo vacío.
    const PLACEHOLDER: &'static str;

    fn filter(&self) -> &ListFilter;
    fn filter_mut(&mut self) -> &mut ListFilter;
    /// La consulta ha cambiado: rehacer las filas.
    fn filter_changed(&mut self, cx: &mut Context<'_, Self>);
    /// Lleva el foco a la lista.
    fn focus_rows(&mut self, window: &mut Window, cx: &mut Context<'_, Self>);
    /// Cambia el alcance.
    fn set_scope(&mut self, all: bool, cx: &mut Context<'_, Self>);
}

/// Alcance de la lista: cuántas filas hay en cada uno con el filtro puesto.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scope {
    pub(crate) all: bool,
    pub(crate) own: usize,
    pub(crate) total: usize,
}

/// Crea el campo si aún no existe y lo vacía si se olvidó la consulta.
pub(crate) fn ensure<V: FilterHost>(view: &mut V, window: &mut Window, cx: &mut Context<'_, V>) {
    if view.filter().input.is_none() {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(V::PLACEHOLDER));
        let subscription =
            cx.subscribe_in(&input, window, |view, _, event, window, cx| match event {
                InputEvent::Change => apply(view, cx),
                InputEvent::PressEnter { .. } => view.focus_rows(window, cx),
                _ => {}
            });
        let filter = view.filter_mut();
        filter.input = Some(input);
        filter._subscription = Some(subscription);
    }
    if std::mem::take(&mut view.filter_mut().stale)
        && let Some(input) = view.filter().input.clone()
    {
        input.update(cx, |state, cx| state.set_value("", window, cx));
    }
}

/// Lee el campo y, si la consulta es otra, rehace las filas.
fn apply<V: FilterHost>(view: &mut V, cx: &mut Context<'_, V>) {
    let Some(input) = view.filter().input.as_ref() else {
        return;
    };
    let query = axf_files::normalize_query(&input.read(cx).value()).unwrap_or_default();
    if query != view.filter().query {
        view.filter_mut().query = query;
        view.filter_changed(cx);
        cx.notify();
    }
}

/// Enfoca el campo; con `text`, lo añade a lo que hubiera.
pub(crate) fn open<V: FilterHost>(
    view: &mut V,
    text: Option<&str>,
    window: &mut Window,
    cx: &mut Context<'_, V>,
) {
    ensure(view, window, cx);
    let Some(input) = view.filter().input.clone() else {
        return;
    };
    if let Some(text) = text {
        input.update(cx, |state, cx| {
            let value = format!("{}{text}", state.value());
            state.set_value(value, window, cx);
        });
        // `set_value` no emite `Change`: se aplica aquí.
        apply(view, cx);
    }
    window.focus(&input.focus_handle(cx), cx);
    cx.notify();
}

/// Quita el filtro.
pub(crate) fn clear<V: FilterHost>(view: &mut V, window: &mut Window, cx: &mut Context<'_, V>) {
    if let Some(input) = view.filter().input.clone() {
        input.update(cx, |state, cx| state.set_value("", window, cx));
    }
    apply(view, cx);
}

/// Escribir con la lista enfocada empieza a filtrar.
pub(crate) fn type_to_filter<V: FilterHost>(
    view: &mut V,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<'_, V>,
) {
    let keystroke = &event.keystroke;
    let modifiers = keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return;
    }
    let Some(text) = keystroke.key_char.as_deref() else {
        return;
    };
    if text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && c != ' ') {
        open(view, Some(text), window, cx);
        cx.stop_propagation();
    }
}

fn render_field<V: FilterHost>(view: &V, window: &Window, cx: &mut Context<'_, V>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let input = view.filter().input.clone();
    let focused = input
        .as_ref()
        .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
    let has_text = input
        .as_ref()
        .is_some_and(|input| !input.read(cx).value().is_empty());
    parts::well(focused, cx)
        .id(SharedString::from(format!("{}-filter", V::ID)))
        .flex_1()
        .h(metrics.control_height_sm())
        .pl(metrics.spacing_sm())
        .pr(metrics.spacing_xxs())
        // Teclas del campo antes que el propio campo: Esc borra (o vuelve a
        // la lista), ↓ y Enter bajan a la lista.
        .capture_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
            let keystroke = &event.keystroke;
            if keystroke.modifiers.modified() {
                return;
            }
            match keystroke.key.as_str() {
                "escape" => {
                    let empty = view
                        .filter()
                        .input
                        .as_ref()
                        .is_none_or(|input| input.read(cx).value().is_empty());
                    if empty {
                        view.focus_rows(window, cx);
                    } else {
                        clear(view, window, cx);
                    }
                    cx.stop_propagation();
                }
                "down" | "enter" => {
                    view.focus_rows(window, cx);
                    cx.stop_propagation();
                }
                _ => {}
            }
        }))
        .child(
            Icon::new(icons::SEARCH)
                .size(IconSize::Sm)
                .color(if focused { ui.muted } else { ui.subtle }),
        )
        .when_some(input, |this, input| {
            this.child(
                div().flex_1().min_w_0().child(
                    TextField::new(input)
                        .size(ControlSize::Sm)
                        .borderless()
                        .aria_label(V::PLACEHOLDER)
                        .full_width(),
                ),
            )
        })
        .when(has_text, |this| {
            this.child(
                div()
                    .id(SharedString::from(format!("{}-filter-clear", V::ID)))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(metrics.control_icon_xs() * 1.25)
                    .rounded(metrics.radius_full())
                    .cursor_pointer()
                    .hover(|this| this.bg(ui.ghost_hover))
                    .tooltip(text_tooltip("Borrar el filtro · Esc"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        clear(view, window, cx);
                        open(view, None, window, cx);
                    }))
                    .child(Icon::new(icons::CLOSE).size(IconSize::Xs).color(ui.muted)),
            )
        })
        .into_any_element()
}

fn render_scope<V: FilterHost>(scope: Scope, cx: &mut Context<'_, V>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let options = [(false, "Proyecto", scope.own), (true, "Todos", scope.total)];
    parts::well(false, cx)
        .flex_shrink_0()
        .h(metrics.control_height_sm())
        .p(metrics.hairline())
        .gap(metrics.hairline())
        .children(options.map(|(all, label, count)| {
            let on = scope.all == all;
            div()
                .id(SharedString::from(format!("{}-scope-{label}", V::ID)))
                .aria_label(label)
                .flex()
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .gap(metrics.spacing_xs())
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_sm())
                .border_1()
                .border_color(if on {
                    ui.accent_muted
                } else {
                    axf_ui::gpui::Hsla::transparent_black()
                })
                .text_size(metrics.palette_detail_size())
                .text_color(if on { ui.text } else { ui.muted })
                .when(on, |this| {
                    this.bg(ui.accent_soft).font_weight(FontWeight::SEMIBOLD)
                })
                .when(!on, |this| {
                    this.hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.set_scope(all, cx);
                    view.focus_rows(window, cx);
                }))
                .child(label)
                .child(
                    div()
                        .text_size(metrics.palette_meta_size())
                        .text_color(if on { ui.accent } else { ui.subtle })
                        .child(count.to_string()),
                )
        }))
        .into_any_element()
}

/// Campo y alcance: en una línea si caben (`units` es el ancho del panel en
/// unidades de fuente). Sin proyecto no hay alcance que elegir.
pub(crate) fn render_bar<V: FilterHost>(
    view: &V,
    scope: Option<Scope>,
    units: f32,
    window: &Window,
    cx: &mut Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let field = render_field(view, window, cx);
    let scope = scope.map(|scope| render_scope::<V>(scope, cx));
    let one_line = units >= ONE_LINE_UNITS;
    div()
        .flex()
        .flex_shrink_0()
        .when(!one_line, |this| this.flex_col())
        .gap(metrics.spacing_xs())
        .px(metrics.spacing_sm())
        .pb(metrics.spacing_sm())
        .child(
            div()
                .flex()
                .when(one_line, |this| this.flex_1().min_w_0())
                .child(field),
        )
        .children(scope)
        .into_any_element()
}

/// Ancho del panel derecho en unidades de fuente.
pub(crate) fn panel_units(stored: Option<u16>, window: &Window, cx: &App) -> f32 {
    let metrics = theme::metrics(cx);
    f32::from(super::dock_width(metrics, window, stored)) / f32::from(metrics.font_size).max(1.0)
}
