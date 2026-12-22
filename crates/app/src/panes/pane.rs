//! Un panel: su tira de pestañas y la terminal activa.
//!
//! El cuerpo acepta pestañas arrastradas: el centro las mueve aquí y los
//! bordes crean un split (ver `drop_zone`).

use axf_ui::components::{Button, EmptyState, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, DragMoveEvent, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    Styled as _, Subscription, Window, div, relative,
};
use axf_ui::{icons, theme};
use axf_workspace::{PaneId, TabId, TerminalId};

use super::drag::TabDrag;
use super::drop_zone::{DropZone, Rect, drop_zone};
use super::tab_geometry::ScrollDir;
use super::tab_peek::TabPeek;
use super::welcome::{WelcomeEvent, WelcomeView};
use crate::model::AppModel;

/// Vista de un panel.
pub(crate) struct PaneView {
    pub(super) pane: PaneId,
    pub(super) model: Entity<AppModel>,
    pub(super) scroll: ScrollHandle,
    hover_zone: Option<DropZone>,
    /// Hueco de la tira bajo una pestaña arrastrada.
    pub(super) drop_slot: Option<usize>,
    /// Último puntero de un arrastre sobre la tira, para recalcular el hueco
    /// mientras el auto-scroll desplaza sin que el ratón se mueva.
    pub(super) drag_pointer: Option<f32>,
    /// Sentido del auto-scroll en curso durante un arrastre.
    pub(super) auto_scroll: Option<ScrollDir>,
    /// Hay una tarea de auto-scroll viva.
    pub(super) auto_scrolling: bool,
    /// Pestaña activa que ya se desplazó a la vista.
    pub(super) revealed: Option<TabId>,
    /// El teclado está en este panel (calculado en cada render).
    pub(super) keyboard: bool,
    /// Ficha de la pestaña bajo el puntero.
    pub(super) peek: TabPeek,
    /// Lanzador abierto desde el `⌄` de la tira.
    pub(super) launcher: Option<super::tab_strip::PaneLauncher>,
    /// Cuándo se cerró el lanzador (ver [`crate::launcher::just_closed`]).
    pub(super) launcher_closed_at: Option<std::time::Instant>,
    /// Bienvenida, mientras el panel no tiene pestañas.
    welcome: Option<(Entity<WelcomeView>, [Subscription; 2])>,
}

impl std::fmt::Debug for PaneView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneView")
            .field("pane", &self.pane)
            .finish_non_exhaustive()
    }
}

impl PaneView {
    pub(super) fn new(pane: PaneId, model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            pane,
            model,
            scroll: ScrollHandle::new(),
            hover_zone: None,
            drop_slot: None,
            drag_pointer: None,
            auto_scroll: None,
            auto_scrolling: false,
            revealed: None,
            keyboard: false,
            peek: TabPeek::default(),
            launcher: None,
            launcher_closed_at: None,
            welcome: None,
        }
    }

    /// `true` si el teclado está en este panel: es el enfocado del modelo y,
    /// su terminal (o la bienvenida, si está vacío) tiene el foco real. Con la sidebar, el
    /// panel derecho o un diálogo enfocados, el panel no se marca.
    fn has_keyboard(&self, window: &Window, cx: &Context<'_, Self>) -> bool {
        let model = self.model.read(cx);
        if model.workspace.focused().pane != self.pane {
            return false;
        }
        if let Some((welcome, _)) = &self.welcome {
            return welcome.focus_handle(cx).contains_focused(window, cx);
        }
        model
            .workspace
            .pane(self.pane)
            .and_then(|pane| pane.active)
            .and_then(|tab| model.workspace.tab(tab))
            .and_then(|tab| model.terminal_view(tab.terminal_id))
            .is_none_or(|view| view.read(cx).has_keyboard(window, cx))
    }

    /// Pestaña activa del panel y su terminal.
    fn active_terminal(&self, cx: &Context<'_, Self>) -> Option<(TabId, TerminalId)> {
        let workspace = &self.model.read(cx).workspace;
        let tab = workspace.pane(self.pane)?.active?;
        Some((tab, workspace.tab(tab)?.terminal_id))
    }

    /// Bienvenida del panel; se crea la primera vez que hace falta.
    fn welcome(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Entity<WelcomeView> {
        if let Some((view, _)) = &self.welcome {
            return view.clone();
        }
        let (model, pane) = (self.model.clone(), self.pane);
        let view = cx.new(|cx| WelcomeView::new(model, pane, window, cx));
        let subscriptions = [
            // El anillo del panel depende de su foco.
            cx.observe(&view, |_, _, cx| cx.notify()),
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                WelcomeEvent::OpenLauncher => {
                    if let Some(project) = this.model.read(cx).workspace.current_project() {
                        this.open_launcher(project, window, cx);
                    }
                }
            }),
        ];
        self.welcome = Some((view.clone(), subscriptions));
        view
    }

    /// Enfoca la bienvenida; `false` si el panel tiene una pestaña.
    pub(super) fn focus_welcome(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if self.active_terminal(cx).is_some() {
            return false;
        }
        let handle = self.welcome(window, cx).focus_handle(cx);
        window.focus(&handle, cx);
        true
    }

    /// Retira la bienvenida al llegar la primera pestaña. Si tenía el
    /// teclado (pestaña abierta en segundo plano), pasa a la terminal.
    fn drop_welcome(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((view, _)) = self.welcome.take() else {
            return;
        };
        if view.focus_handle(cx).contains_focused(window, cx) {
            let pane = self.pane;
            cx.defer_in(window, move |this, window, cx| {
                this.model
                    .update(cx, |model, cx| model.activate_pane(pane, window, cx));
            });
        }
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some((tab, terminal)) = self.active_terminal(cx) else {
            return self.welcome(window, cx).into_any_element();
        };
        self.drop_welcome(window, cx);
        let model = self.model.read(cx);
        if let Some(view) = model.terminal_view(terminal) {
            return view.clone().into_any_element();
        }
        if let Some(error) = model.terminal_error(terminal) {
            let error = error.to_owned();
            return EmptyState::new(
                icons::ALERT_TRIANGLE,
                "No se pudo arrancar la terminal",
                error,
            )
            .action(
                Button::new("pane-retry", "Reintentar")
                    .icon(icons::RESTART)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.model
                            .update(cx, |model, cx| model.restart_terminal(tab, window, cx));
                    })),
            )
            .into_any_element();
        }
        // Pestaña restaurada que aún no arrancó: se crea fuera del render.
        cx.defer_in(window, move |this, window, cx| {
            this.model.update(cx, |model, cx| {
                model.ensure_terminal(tab, false, window, cx)
            });
        });
        div().size_full().into_any_element()
    }

    fn render_drop_overlay(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let zone = self.hover_zone.filter(|_| cx.has_active_drag())?;
        let ui = theme::tokens(cx);
        let metrics = theme::metrics(cx);
        let overlay = div()
            .absolute()
            .rounded(metrics.radius_lg())
            .bg(ui.accent_soft)
            .border_2()
            .border_color(ui.accent_muted);
        let overlay = match zone {
            DropZone::Center => overlay.inset_0(),
            DropZone::Left => overlay.top_0().left_0().h_full().w(relative(0.5)),
            DropZone::Right => overlay.top_0().right_0().h_full().w(relative(0.5)),
            DropZone::Top => overlay.top_0().left_0().w_full().h(relative(0.5)),
            DropZone::Bottom => overlay.bottom_0().left_0().w_full().h(relative(0.5)),
        };
        Some(overlay.into_any_element())
    }
}

impl Render for PaneView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        self.keyboard = self.has_keyboard(window, cx);
        let focused = self.keyboard;
        let multi = self.model.read(cx).workspace.layout().leaves().len() > 1;
        let pane = self.pane;
        let edge = metrics.tab_drop_edge_ratio();
        let strip = self.render_tab_strip(cx);
        let body = self.render_body(window, cx);
        let overlay = self.render_drop_overlay(cx);
        let canvas = theme::terminal_palette(cx).background;
        // Tarjeta de lienzo: con varios paneles, el que tiene el teclado lleva
        // anillo y halo de acento; con uno solo basta el subrayado de la
        // pestaña activa.
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .canvas_surface(ui, metrics, focused && multi)
            .bg(canvas)
            .child(strip)
            .child(
                div()
                    .id(("pane-body", pane.get()))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(body)
                    .children(overlay)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            let focused = this.model.read(cx).workspace.focused().pane == pane;
                            if !focused {
                                this.model
                                    .update(cx, |model, cx| model.activate_pane(pane, window, cx));
                            }
                        }),
                    )
                    .on_drag_move(cx.listener(
                        move |this, event: &DragMoveEvent<TabDrag>, _, cx| {
                            let bounds = event.bounds;
                            let rect = Rect {
                                x: f32::from(bounds.origin.x),
                                y: f32::from(bounds.origin.y),
                                w: f32::from(bounds.size.width),
                                h: f32::from(bounds.size.height),
                            };
                            let position = event.event.position;
                            let inside = bounds.contains(&position);
                            let zone = inside.then(|| {
                                drop_zone(rect, f32::from(position.x), f32::from(position.y), edge)
                            });
                            if zone != this.hover_zone {
                                this.hover_zone = zone;
                                cx.notify();
                            }
                        },
                    ))
                    .on_drop(cx.listener(move |this, drag: &TabDrag, window, cx| {
                        let zone = this.hover_zone.take().unwrap_or(DropZone::Center);
                        let tab = drag.tab;
                        this.model.update(cx, |model, cx| {
                            model.drop_tab_on_pane(tab, pane, zone, window, cx);
                        });
                    }))
                    .when(cx.has_active_drag(), |this| this.cursor_grabbing()),
            )
    }
}
