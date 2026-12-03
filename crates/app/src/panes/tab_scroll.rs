//! Desplazamiento de la tira de pestañas: flechas de overflow, revelar la
//! pestaña activa, auto-scroll e indicador de inserción durante un arrastre.

use std::time::Duration;

use axf_ui::components::{IconButton, IconSize};
use axf_ui::gpui::{
    AnyElement, App, Context, DragMoveEvent, IntoElement, ParentElement as _, ScrollHandle,
    Styled as _, Window, div, point, px,
};
use axf_ui::{icons, theme};
use axf_workspace::TabId;

use super::drag::TabDrag;
use super::pane::PaneView;
use super::tab_geometry::{
    ScrollDir, adjusted_insert_index, autoscroll_dir, insert_slot, is_noop, scroll_by, slot_x,
};

/// Cadencia del auto-scroll mientras el puntero sigue en un borde.
const AUTO_SCROLL_TICK: Duration = Duration::from_millis(30);

/// Estado de overflow que pintó el último render, para repintar si el layout
/// lo cambia (aparecen o se desactivan las flechas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OverflowState {
    pub(super) overflow: bool,
    pub(super) at_start: bool,
    pub(super) at_end: bool,
}

impl OverflowState {
    pub(super) fn of(scroll: &ScrollHandle) -> Self {
        let offset = f32::from(scroll.offset().x);
        let max = f32::from(scroll.max_offset().x);
        Self {
            overflow: max > 0.0,
            at_start: offset >= 0.0,
            at_end: offset <= -max,
        }
    }
}

impl PaneView {
    /// Número de pestañas del panel.
    fn tab_count(&self, cx: &App) -> usize {
        self.model
            .read(cx)
            .workspace
            .pane(self.pane)
            .map_or(0, |pane| pane.tabs.len())
    }

    /// Tramos `(left, right)` visuales de las pestañas medidas en el último
    /// layout. Los bounds de los hijos no incluyen el offset de scroll.
    fn tab_spans(&self, count: usize) -> Vec<(f32, f32)> {
        let offset = f32::from(self.scroll.offset().x);
        (0..count)
            .map_while(|index| self.scroll.bounds_for_item(index))
            .map(|bounds| {
                (
                    f32::from(bounds.left()) + offset,
                    f32::from(bounds.right()) + offset,
                )
            })
            .collect()
    }

    /// Desplaza la tira `delta` píxeles. Devuelve si el offset cambió.
    fn scroll_tabs(&self, delta: f32) -> bool {
        let offset = self.scroll.offset();
        let current = f32::from(offset.x);
        let next = scroll_by(current, f32::from(self.scroll.max_offset().x), delta);
        if next == current {
            return false;
        }
        self.scroll.set_offset(point(px(next), offset.y));
        true
    }

    /// Lleva a la vista la pestaña activa cuando cambia (Ctrl+Tab, sidebar,
    /// pestaña nueva), sin pelear con el scroll manual del usuario.
    pub(super) fn reveal_active(
        &mut self,
        active: Option<TabId>,
        index: Option<usize>,
        cx: &mut Context<'_, Self>,
    ) {
        if active == self.revealed {
            return;
        }
        match index {
            Some(index) if self.scroll.bounds_for_item(index).is_some() => {
                self.scroll.scroll_to_item(index);
                self.revealed = active;
            }
            // Aún sin medir: se reintenta en el siguiente frame.
            Some(_) => cx.notify(),
            None => self.revealed = active,
        }
    }

    /// Flecha de overflow en un sentido.
    pub(super) fn render_scroll_arrow(
        &self,
        dir: ScrollDir,
        state: OverflowState,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let step = f32::from(metrics.tab_scroll_step());
        let (icon, name, disabled) = match dir {
            ScrollDir::Start => (icons::CHEVRON_LEFT, "start", state.at_start),
            ScrollDir::End => (icons::CHEVRON_RIGHT, "end", state.at_end),
        };
        div()
            .flex_shrink_0()
            .child(
                IconButton::new(format!("pane-tabs-{name}-{}", self.pane.get()), icon)
                    .size_px(metrics.control_height_xs())
                    .icon_size(IconSize::Sm)
                    .tooltip("Desplazar pestañas")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.scroll_tabs(dir.delta(step)) {
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    /// Arrastre de una pestaña sobre la zona de la tira (`bounds` incluye las
    /// flechas: pasar por encima de una también desplaza).
    pub(super) fn on_tab_drag_move(
        &mut self,
        event: &DragMoveEvent<TabDrag>,
        cx: &mut Context<'_, Self>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            if self.drop_slot.is_some() || self.auto_scroll.is_some() {
                self.drop_slot = None;
                self.drag_pointer = None;
                self.auto_scroll = None;
                cx.notify();
            }
            return;
        }
        let x = f32::from(position.x);
        self.drag_pointer = Some(x);
        let edge = f32::from(theme::metrics(cx).drag_edge());
        self.auto_scroll = autoscroll_dir(
            x,
            f32::from(event.bounds.left()),
            f32::from(event.bounds.right()),
            edge,
        );
        if self.auto_scroll.is_some() {
            self.start_auto_scroll(cx);
        }
        let slot = Some(self.slot_at(x, cx));
        if slot != self.drop_slot {
            self.drop_slot = slot;
            cx.notify();
        }
    }

    /// Hueco de inserción para una x de ventana.
    fn slot_at(&self, x: f32, cx: &App) -> usize {
        insert_slot(x, &self.tab_spans(self.tab_count(cx)))
    }

    /// Arranca el bucle de auto-scroll si no hay uno vivo.
    fn start_auto_scroll(&mut self, cx: &mut Context<'_, Self>) {
        if self.auto_scrolling {
            return;
        }
        self.auto_scrolling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTO_SCROLL_TICK).await;
                let more = this
                    .update(cx, |this, cx| this.auto_scroll_tick(cx))
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }

    /// Un paso de auto-scroll. Devuelve si el bucle debe seguir.
    fn auto_scroll_tick(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let dir = match self.auto_scroll {
            Some(dir) if cx.has_active_drag() => dir,
            _ => {
                self.auto_scroll = None;
                self.auto_scrolling = false;
                return false;
            }
        };
        let nudge = f32::from(theme::metrics(cx).drag_nudge());
        if !self.scroll_tabs(dir.delta(nudge)) {
            // Extremo alcanzado: el siguiente movimiento lo reanuda si procede.
            self.auto_scroll = None;
            self.auto_scrolling = false;
            return false;
        }
        if let Some(x) = self.drag_pointer {
            self.drop_slot = Some(self.slot_at(x, cx));
        }
        cx.notify();
        true
    }

    /// Suelta una pestaña en la tira: el hueco sale de la posición real del
    /// puntero, el mismo cálculo que pinta el indicador.
    pub(super) fn drop_on_strip(
        &mut self,
        drag: &TabDrag,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let x = f32::from(window.mouse_position().x);
        let count = self.tab_count(cx);
        let spans = self.tab_spans(count);
        let slot = if spans.is_empty() {
            usize::MAX
        } else {
            insert_slot(x, &spans)
        };
        self.drop_slot = None;
        self.drag_pointer = None;
        self.auto_scroll = None;
        let pane = self.pane;
        let tab = drag.tab;
        let from = self
            .model
            .read(cx)
            .workspace
            .pane(pane)
            .and_then(|state| state.tabs.iter().position(|id| *id == tab));
        self.model.update(cx, |model, cx| {
            if is_noop(from, slot) {
                model.activate_tab(tab, window, cx);
            } else {
                let index = adjusted_insert_index(from, slot);
                model.drop_tab_on_strip(tab, pane, index, window, cx);
            }
        });
    }

    /// Barra de inserción, relativa al viewport de la tira.
    pub(super) fn render_insert_marker(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let slot = self.drop_slot.filter(|_| cx.has_active_drag())?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let spans = self.tab_spans(self.tab_count(cx));
        let x = slot_x(slot, &spans, f32::from(metrics.spacing_xxs()))?;
        let viewport = self.scroll.bounds();
        let width = f32::from(metrics.tab_insert_width());
        let max_left = (f32::from(viewport.size.width) - width).max(0.0);
        let left = (x - f32::from(viewport.left()) - width * 0.5).clamp(0.0, max_left);
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(metrics.spacing_xxs())
                .bottom(metrics.spacing_xxs())
                .w(metrics.tab_insert_width())
                .rounded(metrics.hairline())
                .bg(ui.accent)
                .into_any_element(),
        )
    }
}
