//! Pestaña compacta para la tab strip de cada panel.
//!
//! Icono, título, punto de estado y cierre. El cierre aparece al pasar el
//! ratón y, en la pestaña activa sin estado, siempre; con estado, el punto
//! ocupa su carril y cede el sitio al cierre en hover. El drag, el drop y el
//! menú contextual los añade la superficie que la contiene.

use std::path::PathBuf;
use std::rc::Rc;

use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    App, ClickEvent, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div,
};
use crate::{brand, theme};

use super::icon::{IconSize, ProfileIcon, ProfileIconSource};
use super::status::{StatusDot, TabStatus};
use super::{ClickHandler, ControlSize, IconButton, tooltip};

/// Pestaña presentacional de un panel.
#[derive(IntoElement)]
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct TabView {
    id: SharedString,
    title: SharedString,
    icon: Option<ProfileIconSource>,
    active: bool,
    focused: bool,
    status: Option<TabStatus>,
    closable: bool,
    full_width: bool,
    on_click: Option<ClickHandler>,
    on_close: Option<ClickHandler>,
}

impl TabView {
    /// Crea una pestaña.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            active: false,
            focused: false,
            status: None,
            closable: true,
            full_width: false,
            on_click: None,
            on_close: None,
        }
    }

    /// Icono del registro (`icons::*`); las marcas conservan su color.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(ProfileIconSource::Svg(icon));
        self
    }

    /// Imagen en disco (icono de perfil); cae a Tabler si no carga.
    pub fn image_icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(ProfileIconSource::Image(path.into()));
        self
    }

    /// Icono con origen explícito.
    pub fn icon_source(mut self, source: ProfileIconSource) -> Self {
        self.icon = Some(source);
        self
    }

    /// Pestaña activa de su panel.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// El panel de la pestaña tiene el foco (pinta el indicador de acento).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Estado de proceso/agente.
    pub fn status(mut self, status: Option<TabStatus>) -> Self {
        self.status = status;
        self
    }

    /// Permite cerrar.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Ocupa todo el ancho de su contenedor.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Acción al pulsar la pestaña.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Acción de cierre.
    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let ui = state.theme.ui;
        let metrics = state.metrics;
        let active = self.active;
        let focused = self.focused && active;
        let group = SharedString::from(format!("{}-group", self.id));
        let text_color = if active { ui.text } else { ui.muted };
        let token_icon = if focused { ui.accent } else { ui.muted };

        let icon = self.icon.map(|source| {
            let color = match &source {
                ProfileIconSource::Svg(path) => brand::icon_color(path, token_icon),
                ProfileIconSource::Image(_) => token_icon,
            };
            ProfileIcon::new(source)
                .size(IconSize::Custom(metrics.control_icon_sm()))
                .color(color)
        });

        let title = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(self.title.clone());

        // Carril final: punto de estado y/o cierre en el mismo hueco.
        let status = self.status;
        let close_always = active && status.is_none();
        let close = self.closable.then(|| {
            let mut button = IconButton::new(format!("{}-close", self.id), crate::icons::CLOSE)
                .size(ControlSize::Xs)
                .tooltip("Cerrar terminal");
            if let Some(handler) = self.on_close.clone() {
                button = button.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                });
            }
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .when(!close_always, |this| {
                    this.opacity(0.0)
                        .group_hover(group.clone(), |this| this.opacity(1.0))
                })
                .child(button)
        });
        let trailing = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(metrics.control_height_xs())
            .when_some(status, |this, status| {
                this.child(
                    div()
                        .when(self.closable, |this| {
                            this.group_hover(group.clone(), |this| this.opacity(0.0))
                        })
                        .child(StatusDot::new(status)),
                )
            })
            .children(close);

        let on_click = self.on_click.clone();
        // Píldora: la activa se eleva (acento suave si su panel tiene el foco)
        // y, con foco, lleva un subrayado corto de acento.
        let selected_bg = if focused {
            ui.accent_soft
        } else {
            ui.surface_raised
        };
        let underline = focused.then(|| {
            div()
                .absolute()
                .left(metrics.spacing_sm())
                .right(metrics.spacing_sm())
                .bottom_0()
                .h(metrics.selection_bar())
                .rounded(metrics.radius_full())
                .bg(ui.accent)
        });
        div()
            .id(self.id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_sm())
            .pl(metrics.spacing_sm())
            .pr(metrics.spacing_xxs())
            .min_w(metrics.tab_min_width())
            .max_w(metrics.tab_width())
            .when(self.full_width, |this| this.w_full().max_w_full())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .text_size(metrics.font_size * ControlSize::Sm.text_scale())
            .text_color(text_color)
            .when(!self.title.is_empty(), |this| {
                let label = match status {
                    Some(status) => format!("{} · {}", self.title, status.label()),
                    None => self.title.to_string(),
                };
                this.tooltip(tooltip::text_tooltip(label))
            })
            .when(active, |this| this.bg(selected_bg))
            // Una pestaña en segundo plano que pide atención se tiñe: el punto
            // solo es fácil de pasar por alto.
            .when(
                !active && matches!(status, Some(TabStatus::Attention)),
                |this| this.bg(ui.warning_soft),
            )
            .when(!active, |this| {
                this.hover(move |this| this.bg(ui.ghost_hover).text_color(ui.text))
                    .active(move |this| this.bg(ui.ghost_active))
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .children(icon)
            .child(title)
            .child(trailing)
            .children(underline)
    }
}
