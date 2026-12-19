//! Fila de lista para la sidebar: proyectos, terminales y agentes.
//!
//! Sangría por nivel, carril fijo de icono, etiqueta con detalle opcional, un
//! hueco final siempre visible (estado, contador) y un hueco de acciones que
//! solo aparece en hover o en la fila seleccionada.

use std::path::PathBuf;
use std::rc::Rc;

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    AnyElement, App, ClickEvent, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled, Window, div,
    transparent_black,
};
use crate::{brand, theme};

use super::ClickHandler;
use super::icon::{Icon, IconSize, ProfileIcon, ProfileIconSource};

/// Fila de lista presentacional.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks y slots no derivan Debug"
)]
pub struct ListRow {
    id: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    detail_icon: Option<&'static str>,
    indent: usize,
    disclosure: Option<bool>,
    disclosure_lane: bool,
    icon: Option<ProfileIconSource>,
    selected: bool,
    focused: bool,
    focus_fill: bool,
    dimmed: bool,
    emphasis: bool,
    label_color: Option<crate::gpui::Hsla>,
    trailing: Option<AnyElement>,
    actions: Option<AnyElement>,
    on_click: Option<ClickHandler>,
    on_toggle: Option<ClickHandler>,
}

impl ListRow {
    /// Crea una fila.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            detail_icon: None,
            indent: 0,
            disclosure: None,
            disclosure_lane: false,
            icon: None,
            selected: false,
            focused: false,
            focus_fill: false,
            dimmed: false,
            emphasis: false,
            label_color: None,
            trailing: None,
            actions: None,
            on_click: None,
            on_toggle: None,
        }
    }

    /// Texto secundario a la derecha de la etiqueta (ruta, perfil).
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Icono pequeño delante del detalle (la rama de un proyecto).
    pub fn detail_icon(mut self, icon: Option<&'static str>) -> Self {
        self.detail_icon = icon;
        self
    }

    /// Color de la etiqueta (decoraciones git). Manda sobre `dimmed`.
    pub fn label_color(mut self, color: Option<crate::gpui::Hsla>) -> Self {
        self.label_color = color;
        self
    }

    /// Nivel de sangría (0 = raíz).
    pub fn indent(mut self, level: usize) -> Self {
        self.indent = level;
        self
    }

    /// Chevron de plegado: `Some(true)` desplegado, `Some(false)` plegado.
    pub fn disclosure(mut self, expanded: Option<bool>) -> Self {
        self.disclosure = expanded;
        self
    }

    /// Reserva el carril del chevron aunque no haya (hojas de un árbol), para
    /// que sus iconos queden alineados con los de las carpetas.
    pub fn disclosure_lane(mut self, reserve: bool) -> Self {
        self.disclosure_lane = reserve;
        self
    }

    /// Icono del registro (`icons::*`); las marcas conservan su color.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(ProfileIconSource::Svg(icon));
        self
    }

    /// Imagen en disco (icono de perfil).
    pub fn image_icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(ProfileIconSource::Image(path.into()));
        self
    }

    /// Icono con origen explícito.
    pub fn icon_source(mut self, source: ProfileIconSource) -> Self {
        self.icon = Some(source);
        self
    }

    /// Fila seleccionada (pestaña enfocada, proyecto actual).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Foco de teclado visible.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Pinta el foco de teclado como fondo en vez de contorno: para filas
    /// que ya viven dentro de un marco con borde propio.
    pub fn focus_fill(mut self, fill: bool) -> Self {
        self.focus_fill = fill;
        self
    }

    /// Atenúa la etiqueta (proyecto vacío, proceso terminado).
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// Etiqueta en semibold (cabeceras de grupo).
    pub fn emphasis(mut self, emphasis: bool) -> Self {
        self.emphasis = emphasis;
        self
    }

    /// Contenido final siempre visible (estado, contador).
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Acciones que aparecen en hover o con la fila seleccionada.
    pub fn actions(mut self, element: impl IntoElement) -> Self {
        self.actions = Some(element.into_any_element());
        self
    }

    /// Acción al pulsar la fila.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Acción al pulsar el chevron (si no hay, el clic va a `on_click`).
    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ListRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let group = SharedString::from(format!("{}-group", self.id));
        let text_color = self
            .label_color
            .unwrap_or(if self.dimmed { ui.muted } else { ui.text });
        let token_icon = if self.selected { ui.text } else { ui.muted };
        let lane = metrics.icon_lg();

        let disclosure = self.disclosure.map(|expanded| {
            let chevron = if expanded {
                crate::icons::CHEVRON_DOWN
            } else {
                crate::icons::CHEVRON_RIGHT
            };
            let toggle = self.on_toggle.clone();
            div()
                .id(SharedString::from(format!("{}-toggle", self.id)))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(lane)
                .rounded(metrics.radius_sm())
                .hover(move |this| this.bg(ui.sidebar_active))
                .when_some(toggle, |this, handler| {
                    this.on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx);
                    })
                })
                .child(Icon::new(chevron).size(IconSize::Sm).color(ui.muted))
        });

        let lane_spacer = (self.disclosure.is_none() && self.disclosure_lane)
            .then(|| div().flex_shrink_0().size(lane));

        let icon = self.icon.map(|source| {
            let color = match &source {
                ProfileIconSource::Svg(path) => brand::icon_color(path, token_icon),
                ProfileIconSource::Image(_) => token_icon,
            };
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(lane)
                .child(ProfileIcon::new(source).size(IconSize::Md).color(color))
        });

        // Con icono en el detalle, centrado: un icono no tiene línea base.
        let label = div()
            .flex()
            .when(self.detail_icon.is_none(), |this| this.items_baseline())
            .when(self.detail_icon.is_some(), |this| this.items_center())
            .gap(metrics.spacing_xs())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(
                div()
                    .flex_shrink_0()
                    .max_w_full()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(text_color)
                    .when(self.emphasis, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .child(self.label.clone()),
            )
            .when_some(self.detail.clone(), |this, detail| {
                let icon = self.detail_icon.map(|icon| {
                    div()
                        .flex_shrink_0()
                        .child(Icon::new(icon).size(IconSize::Xs).color(ui.subtle))
                });
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_xxs())
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.subtle)
                        .children(icon)
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(detail),
                        ),
                )
            });

        let selected = self.selected;
        let actions = self.actions.map(|actions| {
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xxs())
                .flex_shrink_0()
                .when(!selected, |this| {
                    this.opacity(0.0)
                        .group_hover(group.clone(), |this| this.opacity(1.0))
                })
                .child(actions)
        });

        let on_click = self.on_click.clone();
        // Barra de acento a la izquierda de la fila seleccionada.
        let bar = selected.then(|| {
            div()
                .absolute()
                .left_0()
                .top(metrics.spacing_xs())
                .bottom(metrics.spacing_xs())
                .w(metrics.selection_bar())
                .rounded(metrics.radius_full())
                .bg(ui.accent)
        });
        div()
            .id(self.id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.row_height())
            .pl(metrics.spacing_xs() + metrics.list_indent() * self.indent as f32)
            .pr(metrics.spacing_xs())
            .rounded(metrics.item_radius())
            .border_1()
            .border_color(if self.focused && !self.focus_fill {
                ui.focus
            } else {
                transparent_black()
            })
            .text_size(metrics.text_md())
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .when(selected, |this| this.bg(ui.accent_soft))
            .when(self.focused && self.focus_fill && !selected, |this| {
                this.bg(ui.ghost_active)
            })
            .when(!selected, |this| {
                this.hover(move |this| this.bg(ui.sidebar_hover))
                    .active(move |this| this.bg(ui.sidebar_active))
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .children(bar)
            .children(disclosure)
            .children(lane_spacer)
            .children(icon)
            .child(label)
            .children(actions)
            .children(self.trailing)
    }
}
