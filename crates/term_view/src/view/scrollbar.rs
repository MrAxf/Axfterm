//! Scrollbar overlay: oculta en reposo, aparece con el scroll, al acercar el
//! ratón al borde derecho o al arrastrar, y se desvanece después.
//!
//! La geometría y el mapeo del arrastre son puros (`crate::scrollbar`); aquí
//! solo se guarda el estado de interacción y se habla con el parser.

use super::TerminalView;
use crate::element::ScrollbarPaint;
use crate::scrollbar::{self, FADE, HOLD, ScrollbarGeometry};
use axf_ui::gpui::{Bounds, Context, Pixels, Point};
use std::time::{Duration, Instant};

/// Intervalo entre repintados del desvanecido.
const FADE_FRAME: Duration = Duration::from_millis(32);
/// Opacidad mínima de la barra con la búsqueda abierta.
const SEARCH_OPACITY: f32 = 0.7;

/// Estado de interacción de la barra.
#[derive(Debug, Default)]
pub(super) struct ScrollbarState {
    last_activity: Option<Instant>,
    hovered: bool,
    drag: Option<ScrollDrag>,
}

/// Arrastre en curso del pulgar.
#[derive(Clone, Copy, Debug)]
struct ScrollDrag {
    /// Distancia del puntero al borde superior del pulgar.
    grab: f32,
    /// Último `display_offset` pedido al parser.
    target: usize,
}

impl TerminalView {
    /// Geometría actual de la barra y caja del grid, si hay historial.
    fn scrollbar_geometry(&self) -> Option<(ScrollbarGeometry, Bounds<Pixels>)> {
        let bounds = self.grid_bounds?;
        let state = self.state.borrow();
        let line_height = f32::from(self.metrics.line_height);
        ScrollbarGeometry::new(
            line_height * state.rows as f32,
            state.rows,
            state.history_size,
            state.display_offset,
            line_height,
        )
        .map(|geometry| (geometry, bounds))
    }

    /// `true` si `position` cae en la franja de la barra (borde derecho del
    /// grid más el padding).
    fn in_scrollbar_lane(&self, position: Point<Pixels>, bounds: Bounds<Pixels>) -> bool {
        let reach = self.style.scrollbar_width.1 * 2.0;
        let right = bounds.right();
        position.x >= right - reach
            && position.x <= right + self.style.padding
            && position.y >= bounds.top()
            && position.y <= bounds.bottom()
    }

    /// Marca actividad: la barra se muestra y se programa su desvanecido.
    pub(super) fn touch_scrollbar(&mut self, cx: &mut Context<'_, Self>) {
        self.scrollbar.last_activity = Some(Instant::now());
        cx.notify();
        self._scrollbar_fade = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let mut remaining = FADE.as_millis() / FADE_FRAME.as_millis() + 1;
            while remaining > 0 {
                cx.background_executor().timer(FADE_FRAME).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                remaining -= 1;
            }
        }));
    }

    /// Cómo pintar la barra en este frame; `None` si no se ve.
    pub(super) fn scrollbar_paint(&self) -> Option<ScrollbarPaint> {
        let active = self.scrollbar.drag.is_some() || self.scrollbar.hovered;
        let opacity = if active {
            1.0
        } else {
            self.scrollbar
                .last_activity
                .map_or(0.0, |at| scrollbar::opacity(at.elapsed()))
        };
        // Con la búsqueda abierta la barra no se desvanece: lleva las marcas
        // de las coincidencias.
        let opacity = if self.find.is_some() {
            opacity.max(SEARCH_OPACITY)
        } else {
            opacity
        };
        (opacity > 0.0).then(|| {
            let (rest, hover) = self.style.scrollbar_width;
            ScrollbarPaint {
                opacity,
                width: if active { hover } else { rest },
                emphasized: active,
                lane: self.style.padding,
            }
        })
    }

    /// Pulsación izquierda: empieza un arrastre si cae en la barra.
    pub(super) fn scrollbar_mouse_down(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some((geometry, bounds)) = self.scrollbar_geometry() else {
            return false;
        };
        if !self.in_scrollbar_lane(position, bounds) {
            return false;
        }
        let y = f32::from(position.y - bounds.top());
        let grab = if geometry.hits_thumb(y) {
            y - geometry.thumb_top
        } else {
            geometry.thumb_height / 2.0
        };
        let target = self.state.borrow().display_offset;
        self.scrollbar.drag = Some(ScrollDrag { grab, target });
        self.drag_scrollbar_to(position, cx);
        true
    }

    /// Movimiento: arrastra el pulgar o actualiza el hover. Devuelve `true`
    /// si el evento era de la barra.
    pub(super) fn scrollbar_mouse_move(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if self.scrollbar.drag.is_some() {
            self.drag_scrollbar_to(position, cx);
            return true;
        }
        let over = self
            .scrollbar_geometry()
            .is_some_and(|(_, bounds)| self.in_scrollbar_lane(position, bounds));
        if over != self.scrollbar.hovered {
            self.scrollbar.hovered = over;
            self.touch_scrollbar(cx);
        }
        false
    }

    /// Fin del arrastre. Devuelve `true` si había uno.
    pub(super) fn scrollbar_mouse_up(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.scrollbar.drag.take().is_none() {
            return false;
        }
        self.touch_scrollbar(cx);
        true
    }

    fn drag_scrollbar_to(&mut self, position: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let Some((geometry, bounds)) = self.scrollbar_geometry() else {
            self.scrollbar.drag = None;
            return;
        };
        let Some(drag) = self.scrollbar.drag.as_mut() else {
            return;
        };
        let top = f32::from(position.y - bounds.top()) - drag.grab;
        let offset = geometry.offset_for_thumb_top(top);
        let delta = offset as i64 - drag.target as i64;
        if delta != 0
            && let Some(parser) = &self.parser
            && parser.scroll(delta as i32)
        {
            drag.target = offset;
        }
        self.touch_scrollbar(cx);
    }
}
