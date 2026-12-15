//! `FindBar`: barra flotante de búsqueda de una terminal, con su propia
//! entidad (regla 3). Solo recoge la consulta y muestra el recuento; la
//! terminal la traduce a comandos del motor.

use super::status_label;
use crate::{CloseFind, FIND_CONTEXT, FindNext, FindPrevious};
use axf_core::{SearchDirection, SearchQuery, SearchStatus};
use axf_ui::components::surface::SurfaceExt as _;
use axf_ui::components::{IconButton, IconSize, TextField, text_tooltip};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use axf_ui::{icons, theme};

/// Lo que la barra pide a su terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FindBarEvent {
    /// La consulta cambió (texto u opciones).
    Query(SearchQuery),
    /// Saltar a la coincidencia siguiente o anterior.
    Step(SearchDirection),
    /// Cerrar la barra.
    Close,
}

/// Opción conmutable de la consulta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toggle {
    Case,
    Word,
    Regex,
}

/// Conmutadores: `(opción, rótulo, descripción)`.
const TOGGLES: &[(Toggle, &str, &str)] = &[
    (Toggle::Case, "Aa", "Distinguir mayúsculas"),
    (Toggle::Word, "ab", "Palabra completa"),
    (Toggle::Regex, ".*", "Expresión regular"),
];

/// Barra de búsqueda.
pub(crate) struct FindBar {
    input: Entity<InputState>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    /// Último recuento del motor.
    status: Option<SearchStatus>,
    /// La terminal está en la pantalla alternativa (sin historial).
    alt_screen: bool,
    _input_events: Subscription,
}

impl EventEmitter<FindBarEvent> for FindBar {}

impl Focusable for FindBar {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl FindBar {
    /// Crea la barra con `seed` como texto inicial.
    pub(crate) fn new(seed: Option<&str>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar en la terminal"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.emit_query(cx),
            InputEvent::PressEnter { shift, .. } => {
                let direction = if *shift {
                    SearchDirection::Previous
                } else {
                    SearchDirection::Next
                };
                cx.emit(FindBarEvent::Step(direction));
            }
            _ => {}
        });
        let bar = Self {
            input,
            case_sensitive: false,
            whole_word: false,
            regex: false,
            status: None,
            alt_screen: false,
            _input_events: subscription,
        };
        bar.seed(seed, window, cx);
        bar
    }

    /// Enfoca el campo y selecciona su texto.
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Sustituye el texto (selección de la terminal) y relanza la búsqueda.
    pub(crate) fn seed(&self, seed: Option<&str>, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(seed) = seed.map(str::trim).filter(|seed| !seed.is_empty()) else {
            return;
        };
        // Solo la primera línea: el campo es de una línea.
        let seed = seed.lines().next().unwrap_or(seed).to_owned();
        self.input
            .update(cx, |input, cx| input.set_value(seed, window, cx));
        // `set_value` no emite `Change`.
        self.emit_query(cx);
    }

    /// Consulta actual.
    pub(crate) fn query(&self, cx: &App) -> SearchQuery {
        SearchQuery {
            text: self.input.read(cx).value().to_string(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    /// Actualiza el recuento y el aviso de pantalla alternativa.
    pub(crate) fn set_status(
        &mut self,
        status: Option<&SearchStatus>,
        alt_screen: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if self.status.as_ref() == status && self.alt_screen == alt_screen {
            return;
        }
        self.status = status.cloned();
        self.alt_screen = alt_screen;
        cx.notify();
    }

    fn emit_query(&self, cx: &mut Context<'_, Self>) {
        cx.emit(FindBarEvent::Query(self.query(cx)));
    }

    fn toggle(&mut self, toggle: Toggle, cx: &mut Context<'_, Self>) {
        let flag = self.flag_mut(toggle);
        *flag = !*flag;
        self.emit_query(cx);
        cx.notify();
    }

    fn flag(&self, toggle: Toggle) -> bool {
        match toggle {
            Toggle::Case => self.case_sensitive,
            Toggle::Word => self.whole_word,
            Toggle::Regex => self.regex,
        }
    }

    fn flag_mut(&mut self, toggle: Toggle) -> &mut bool {
        match toggle {
            Toggle::Case => &mut self.case_sensitive,
            Toggle::Word => &mut self.whole_word,
            Toggle::Regex => &mut self.regex,
        }
    }

    fn render_toggle(
        &self,
        toggle: Toggle,
        label: &'static str,
        tooltip: &'static str,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let ui = theme::tokens(cx);
        let metrics = theme::metrics(cx);
        let on = self.flag(toggle);
        div()
            .id(SharedString::from(format!("find-toggle-{label}")))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .h(metrics.control_height_xs())
            .min_w(metrics.control_height_xs())
            .px(metrics.spacing_xxs())
            .rounded(metrics.radius_sm())
            .text_size(metrics.text_xs())
            .text_color(if on { ui.text } else { ui.muted })
            .when(on, |this| this.bg(ui.accent_soft))
            .cursor_pointer()
            .hover(move |this| this.bg(ui.ghost_hover))
            .tooltip(text_tooltip(tooltip))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(toggle, cx)))
            .child(label)
            .into_any_element()
    }

    fn step_button(
        &self,
        id: &'static str,
        icon: &'static str,
        label: &'static str,
        event: FindBarEvent,
        cx: &mut Context<'_, Self>,
    ) -> IconButton {
        let this = cx.entity().downgrade();
        IconButton::new(id, icon)
            .icon_size(IconSize::Sm)
            .size_px(theme::metrics(cx).control_height_xs())
            .tooltip(label)
            .aria_label(label)
            .on_click(move |_, _, cx| {
                let event = event.clone();
                this.update(cx, |_, cx| cx.emit(event)).ok();
            })
    }
}

impl Render for FindBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let ui = theme::tokens(cx);
        let metrics = theme::metrics(cx);
        let has_text = !self.input.read(cx).value().is_empty();
        let label = status_label(self.status.as_ref(), has_text);
        let error = self
            .status
            .as_ref()
            .is_some_and(|status| status.error.is_some());
        let toggles: Vec<AnyElement> = TOGGLES
            .iter()
            .map(|(toggle, label, tooltip)| self.render_toggle(*toggle, label, tooltip, cx))
            .collect();
        let previous = self.step_button(
            "find-previous",
            icons::CHEVRON_UP,
            "Anterior (Mayús+Intro)",
            FindBarEvent::Step(SearchDirection::Previous),
            cx,
        );
        let next = self.step_button(
            "find-next",
            icons::CHEVRON_DOWN,
            "Siguiente (Intro)",
            FindBarEvent::Step(SearchDirection::Next),
            cx,
        );
        let close = self.step_button(
            "find-close",
            icons::CLOSE,
            "Cerrar (Esc)",
            FindBarEvent::Close,
            cx,
        );

        div()
            .key_context(FIND_CONTEXT)
            .on_action(cx.listener(|_, _: &FindNext, _, cx| {
                cx.emit(FindBarEvent::Step(SearchDirection::Next));
            }))
            .on_action(cx.listener(|_, _: &FindPrevious, _, cx| {
                cx.emit(FindBarEvent::Step(SearchDirection::Previous));
            }))
            .on_action(cx.listener(|_, _: &CloseFind, _, cx| cx.emit(FindBarEvent::Close)))
            // Respaldo: si el campo deja pasar `Esc` sin despachar la acción.
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    cx.emit(FindBarEvent::Close);
                }
            }))
            // Los clics en la barra no llegan a la terminal (selección, foco).
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap(metrics.spacing_xxs())
            .w(metrics.find_bar_width())
            .p(metrics.spacing_xs())
            .overlay_surface(ui, metrics)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .child(div().flex_1().min_w_0().child(
                        TextField::new(self.input.clone()).aria_label("Buscar en la terminal"),
                    ))
                    .children(toggles),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .pl(metrics.spacing_xxs())
                            .text_size(metrics.text_xs())
                            .text_color(if error { ui.danger } else { ui.muted })
                            .child(label),
                    )
                    .when(self.alt_screen, |this| {
                        this.child(
                            div()
                                .flex_shrink_0()
                                .text_size(metrics.text_xs())
                                .text_color(ui.subtle)
                                .child("Solo pantalla visible"),
                        )
                    })
                    .child(previous)
                    .child(next)
                    .child(close),
            )
    }
}
