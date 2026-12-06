//! Tamaño, posición y maximizado de la ventana al cerrarse, y el ajuste que
//! la devuelve entera al área visible de la pantalla al reabrir.
//!
//! Las coordenadas son píxeles lógicos del monitor en que estaba la ventana;
//! la app las traduce desde y hacia GPUI.

use serde::{Deserialize, Serialize};

use crate::Rect;

/// Estado de la ventana guardado en la sesión.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    /// Borde izquierdo (tamaño restaurado si estaba maximizada).
    pub x: f32,
    /// Borde superior.
    pub y: f32,
    /// Ancho.
    pub width: f32,
    /// Alto.
    pub height: f32,
    /// Estaba maximizada.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
    /// Identificador estable del monitor (uuid), si se conoce.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

impl WindowState {
    /// Rectángulo guardado, o `None` si sus valores no sirven (no finitos o
    /// tamaño nulo).
    pub fn rect(&self) -> Option<Rect> {
        let values = [self.x, self.y, self.width, self.height];
        let valid =
            values.iter().all(|value| value.is_finite()) && self.width > 0.0 && self.height > 0.0;
        valid.then_some(Rect {
            x: self.x,
            y: self.y,
            w: self.width,
            h: self.height,
        })
    }
}

/// Ajusta `saved` para que quede entero dentro de `area`.
///
/// Si ya cabe se devuelve intacto. Si no, se encoge lo necesario (sin bajar
/// del mínimo salvo que el área sea más pequeña) y se desplaza lo justo para
/// que ningún borde, barra superior incluida, quede fuera.
pub fn fit_rect(saved: Rect, area: Rect, min_width: f32, min_height: f32) -> Rect {
    let inside = saved.x >= area.x
        && saved.y >= area.y
        && saved.right() <= area.right()
        && saved.bottom() <= area.bottom();
    if inside {
        return saved;
    }
    let w = saved.w.max(min_width).min(area.w);
    let h = saved.h.max(min_height).min(area.h);
    Rect {
        x: saved.x.clamp(area.x, area.right() - w),
        y: saved.y.clamp(area.y, area.bottom() - h),
        w,
        h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1920.0,
        h: 1040.0,
    };

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_window_inside_the_area_is_kept() {
        let saved = rect(100.0, 50.0, 1280.0, 800.0);
        assert_eq!(fit_rect(saved, AREA, 720.0, 480.0), saved);
    }

    #[test]
    fn a_title_bar_above_the_screen_is_brought_down() {
        let fitted = fit_rect(rect(100.0, -30.0, 1280.0, 800.0), AREA, 720.0, 480.0);
        assert_eq!(fitted, rect(100.0, 0.0, 1280.0, 800.0));
    }

    #[test]
    fn a_window_past_the_right_and_bottom_edges_is_moved_in() {
        let fitted = fit_rect(rect(1000.0, 600.0, 1280.0, 800.0), AREA, 720.0, 480.0);
        assert_eq!(fitted, rect(640.0, 240.0, 1280.0, 800.0));
    }

    #[test]
    fn a_window_larger_than_the_area_shrinks_to_it() {
        let fitted = fit_rect(rect(-50.0, -50.0, 3000.0, 2000.0), AREA, 720.0, 480.0);
        assert_eq!(fitted, AREA);
    }

    #[test]
    fn the_area_wins_over_the_minimum_size() {
        let small = rect(10.0, 20.0, 640.0, 400.0);
        let fitted = fit_rect(rect(0.0, 0.0, 800.0, 600.0), small, 720.0, 480.0);
        assert_eq!(fitted, small);
    }

    #[test]
    fn an_area_on_a_secondary_monitor_is_respected() {
        let left = rect(-1920.0, 0.0, 1920.0, 1040.0);
        let fitted = fit_rect(rect(-100.0, 100.0, 1280.0, 800.0), left, 720.0, 480.0);
        assert_eq!(fitted, rect(-1280.0, 100.0, 1280.0, 800.0));
    }

    #[test]
    fn invalid_values_are_rejected() {
        let mut state = WindowState {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
            maximized: false,
            display: None,
        };
        assert!(state.rect().is_some());
        state.width = f32::NAN;
        assert!(state.rect().is_none());
        state.width = 0.0;
        assert!(state.rect().is_none());
    }
}
