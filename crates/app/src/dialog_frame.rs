//! Marco común de los diálogos modales con pasos (carpeta WSL y SSH, asistente
//! de perfil SSH): cabecera con insignia, píldoras de paso y de elección,
//! tarjetas elegibles, avisos y botonera. Cada diálogo decide qué pone en cada
//! hueco.

use axf_ui::components::{ControlSize, Icon, IconButton, IconSize, Kbd};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

/// Callback de clic de una pieza del marco.
pub(crate) type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Cabecera: insignia con icono, título y subtítulo; `trailing` (pasos) y el
/// botón de cerrar a la derecha.
pub(crate) fn header<V>(
    icon: &'static str,
    title: &'static str,
    subtitle: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let badge = metrics.control_height_md();
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_md())
        .px(metrics.spacing_lg())
        .pt(metrics.spacing_lg())
        .pb(metrics.spacing_md())
        .child(
            div()
                .flex_shrink_0()
                .size(badge)
                .flex()
                .items_center()
                .justify_center()
                .rounded(metrics.radius_md())
                .bg(ui.accent_soft)
                .border_1()
                .border_color(ui.accent_muted)
                .child(Icon::new(icon).size(IconSize::Md).color(ui.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_color(ui.text)
                        .text_size(metrics.palette_label_size())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(ui.muted)
                        .text_size(metrics.palette_detail_size())
                        .child(subtitle.into()),
                ),
        )
        .when_some(trailing, |this, trailing| this.child(trailing))
        .child(
            IconButton::new("folder-dialog-close", icons::CLOSE)
                .size(ControlSize::Sm)
                .tooltip("Cerrar · Esc")
                .on_click(on_close),
        )
        .into_any_element()
}

/// Fila de contexto bajo la cabecera (distros, conexión).
pub(crate) fn context_row<V>(cx: &Context<'_, V>) -> axf_ui::gpui::Div {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(metrics.spacing_xs())
        .px(metrics.spacing_lg())
        .pb(metrics.spacing_md())
}

/// Etiqueta sutil al inicio de una fila de contexto («Distro»).
pub(crate) fn context_label<V>(label: &'static str, cx: &Context<'_, V>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .mr(metrics.spacing_xs())
        .text_size(metrics.palette_meta_size())
        .text_color(ui.subtle)
        .child(label)
        .into_any_element()
}

/// Píldora elegible (una distro). Sin `on_click` es fija: la única opción.
pub(crate) fn choice_pill<V>(
    id: impl Into<SharedString>,
    icon: &'static str,
    label: impl Into<SharedString>,
    on: bool,
    on_click: Option<OnClick>,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let fixed = on_click.is_none();
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .h(metrics.control_height_sm())
        .pl(metrics.spacing_sm())
        .pr(metrics.spacing_md())
        .rounded(metrics.radius_full())
        .border_1()
        .border_color(if on { ui.accent_muted } else { ui.divider })
        .when(on, |this| this.bg(ui.accent_soft))
        .text_size(metrics.text_sm())
        .text_color(if on || fixed { ui.text } else { ui.muted })
        .when(on, |this| this.font_weight(FontWeight::SEMIBOLD))
        .child(
            Icon::new(icon)
                .size(IconSize::Sm)
                .color(axf_ui::brand::icon_color(icon, ui.muted)),
        )
        .child(label.into())
        .when_some(on_click, |this, on_click| {
            this.cursor_pointer()
                .hover(move |this| this.bg(if on { ui.accent_soft } else { ui.ghost_hover }))
                .on_click(on_click)
        })
        .into_any_element()
}

/// Aviso en tarjeta: `color` tiñe borde, fondo e icono.
pub(crate) fn alert<V>(
    icon: &'static str,
    color: Hsla,
    body: impl IntoElement,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_start()
        .gap(metrics.spacing_sm())
        .mx(metrics.spacing_md())
        .mt(metrics.spacing_md())
        .px(metrics.spacing_md())
        .py(metrics.spacing_sm())
        .rounded(metrics.radius_md())
        .bg(color.opacity(0.13))
        .border_1()
        .border_color(color.opacity(0.4))
        .text_size(metrics.palette_detail_size())
        .text_color(ui.text)
        .child(
            div()
                .pt(metrics.spacing_xxs())
                .child(Icon::new(icon).size(IconSize::Sm).color(color)),
        )
        .child(div().flex_1().min_w_0().child(body))
        .into_any_element()
}

/// Botonera: atajos a la izquierda y botones a la derecha, sin franja.
pub(crate) fn footer<V>(
    hints: Vec<AnyElement>,
    buttons: Vec<AnyElement>,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_md())
        .px(metrics.spacing_lg())
        .pt(metrics.spacing_md())
        .pb(metrics.spacing_lg())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(metrics.spacing_md())
                .children(hints),
        )
        .children(buttons)
        .into_any_element()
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

/// Estado de una píldora de paso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepState {
    Done,
    Current,
    Pending,
}

/// Píldora de paso («1 Perfil»): número en círculo, o ✓ si está hecho.
/// Con `back` (tooltip y clic), un paso hecho vuelve a él al pulsarlo.
pub(crate) fn step_pill<V>(
    id: impl Into<SharedString>,
    number: usize,
    label: &'static str,
    state: StepState,
    back: Option<(&'static str, OnClick)>,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let current = state == StepState::Current;
    let (badge_bg, badge_fg) = match state {
        StepState::Done => (ui.success.opacity(0.15), ui.success),
        StepState::Current => (ui.accent, ui.accent_text),
        StepState::Pending => (ui.divider, ui.muted),
    };
    let digit_size = metrics.palette_meta_size() * 0.9;
    let (pill_height, badge_size) = metrics.step_pill();
    let badge = div()
        // Mismo margen arriba, abajo y a la izquierda dentro de la píldora.
        .size(badge_size)
        .flex()
        .items_center()
        .justify_center()
        .rounded(metrics.radius_full())
        .bg(badge_bg)
        .text_color(badge_fg)
        .text_size(digit_size)
        .font_weight(FontWeight::SEMIBOLD)
        .map(|this| match state {
            StepState::Done => {
                this.child(Icon::new(icons::CHECK).size(IconSize::Xs).color(badge_fg))
            }
            // La caja de texto reserva hueco para los descendentes y un
            // dígito no tiene: sin el relleno queda un píxel bajo (el
            // relleno inferior sube el centro la mitad). El ✓ ya está
            // centrado.
            _ => this.child(number.to_string()),
        });
    div()
        .id(id.into())
        .h(pill_height)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(metrics.spacing_xs())
        .pl((pill_height - badge_size) / 2.0 - metrics.hairline())
        .pr(metrics.spacing_sm())
        .rounded(metrics.radius_full())
        .border_1()
        .border_color(if current { ui.accent_muted } else { ui.divider })
        .when(current, |this| this.bg(ui.accent_soft))
        .text_size(metrics.palette_meta_size())
        .text_color(match state {
            StepState::Current => ui.text,
            StepState::Done => ui.muted,
            StepState::Pending => ui.subtle,
        })
        .when(current, |this| this.font_weight(FontWeight::SEMIBOLD))
        .child(badge)
        .child(label)
        .when_some(
            back.filter(|_| state == StepState::Done),
            |this, (tooltip, on_click)| {
                this.cursor_pointer()
                    .hover(|this| this.bg(ui.ghost_hover).text_color(ui.text))
                    .tooltip(axf_ui::components::text_tooltip(tooltip))
                    .on_click(on_click)
            },
        )
        .into_any_element()
}

/// Separador `›` entre píldoras de paso.
pub(crate) fn step_separator<V>(cx: &Context<'_, V>) -> AnyElement {
    let ui = theme::tokens(cx);
    Icon::new(icons::CHEVRON_RIGHT)
        .size(IconSize::Xs)
        .color(ui.subtle)
        .into_any_element()
}

/// Contenido de una tarjeta elegible.
pub(crate) struct Card {
    pub(crate) icon: &'static str,
    pub(crate) title: SharedString,
    pub(crate) detail: SharedString,
    /// El detalle es técnico (`user@host:22`): va en monoespaciada.
    pub(crate) mono: bool,
    pub(crate) selected: bool,
    /// Borde discontinuo: la acción de crear algo nuevo.
    pub(crate) dashed: bool,
}

/// Tarjeta elegible (perfil SSH, origen del asistente): la elegida lleva
/// borde de acento, halo y `enter`.
pub(crate) fn choice_card<V>(
    id: impl Into<SharedString>,
    card: Card,
    on_click: OnClick,
    cx: &Context<'_, V>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    let Card {
        icon,
        title,
        detail,
        mono: mono_detail,
        selected,
        dashed,
    } = card;
    let line = |text: SharedString, color: Hsla| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(color)
            .child(text)
    };
    div()
        .id(id.into())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(metrics.spacing_md())
        .px(metrics.spacing_sm())
        .py(metrics.spacing_sm())
        .rounded(metrics.radius_lg())
        .border_1()
        .cursor_pointer()
        .map(|this| match (selected, dashed) {
            (true, true) => this.bg(ui.accent_soft).border_color(ui.accent_muted),
            (true, false) => this
                .bg(ui.ghost_hover)
                .border_color(ui.accent_muted)
                .shadow(vec![metrics.focus_glow(ui.glow)]),
            (false, true) => this.border_color(ui.border),
            (false, false) => this
                .bg(ui.background.opacity(0.55))
                .border_color(ui.divider),
        })
        .when(dashed, |this| this.border_dashed())
        .when(!selected, |this| {
            this.hover(|this| this.border_color(ui.border))
        })
        .on_click(on_click)
        .child(
            div()
                .flex_shrink_0()
                .size(metrics.control_height_md())
                .flex()
                .items_center()
                .justify_center()
                .rounded(metrics.radius_md())
                .bg(if selected {
                    ui.accent_soft
                } else {
                    ui.ghost_hover
                })
                .child(Icon::new(icon).size(IconSize::Md).color(if selected {
                    ui.accent
                } else {
                    ui.muted
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    line(title, ui.text)
                        .text_size(metrics.palette_label_size())
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    line(detail, ui.subtle)
                        .text_size(metrics.palette_detail_size())
                        .when(mono_detail, |this| this.font_family(mono)),
                ),
        )
        .when(selected, |this| this.child(Kbd::new("enter")))
        .into_any_element()
}

/// Lista desplazable de tarjetas, con hueco para que el scroll no recorte el
/// halo de la elegida.
pub(crate) fn card_list<V>(
    id: &'static str,
    cards: Vec<AnyElement>,
    cx: &Context<'_, V>,
) -> axf_ui::gpui::Stateful<axf_ui::gpui::Div> {
    let metrics = theme::metrics(cx);
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(metrics.spacing_xs())
        .mx(metrics.spacing_xs())
        .p(metrics.spacing_sm())
        .max_h(metrics.dialog_list_max_height() * 1.3)
        .overflow_y_scroll()
        .children(cards)
}

/// Nota suave con icono (ayuda bajo una lista).
pub(crate) fn note<V>(
    icon: &'static str,
    body: impl IntoElement,
    cx: &Context<'_, V>,
) -> axf_ui::gpui::Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_start()
        .gap(metrics.spacing_sm())
        .text_size(metrics.palette_detail_size())
        .text_color(ui.muted)
        .child(
            div()
                .pt(metrics.spacing_xxs())
                .child(Icon::new(icon).size(IconSize::Sm).color(ui.subtle)),
        )
        .child(div().flex_1().min_w_0().child(body))
}
