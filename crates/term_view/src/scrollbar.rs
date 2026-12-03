//! Scrollbar overlay del historial: geometría del pulgar, mapeo de arrastre a
//! `display_offset` y desvanecido tras la última actividad. Funciones puras;
//! la vista guarda el estado y el elemento pinta.

use std::time::Duration;

/// Tiempo que la barra queda visible tras la última actividad.
pub(crate) const HOLD: Duration = Duration::from_millis(900);
/// Duración del desvanecido posterior.
pub(crate) const FADE: Duration = Duration::from_millis(240);

/// Geometría vertical de la barra, relativa al borde superior del track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollbarGeometry {
    pub(crate) track_height: f32,
    pub(crate) thumb_top: f32,
    pub(crate) thumb_height: f32,
    history: usize,
}

impl ScrollbarGeometry {
    /// Geometría para `rows` visibles sobre `history` líneas de historial,
    /// desplazadas `display_offset` hacia arriba. `None` sin historial.
    pub(crate) fn new(
        track_height: f32,
        rows: usize,
        history: usize,
        display_offset: usize,
        min_thumb: f32,
    ) -> Option<Self> {
        if history == 0 || rows == 0 || track_height <= 0.0 {
            return None;
        }
        let total = (rows + history) as f32;
        let thumb_height = (track_height * rows as f32 / total)
            .max(min_thumb)
            .min(track_height);
        let max_top = track_height - thumb_height;
        let offset = display_offset.min(history) as f32 / history as f32;
        Some(Self {
            track_height,
            thumb_top: max_top * (1.0 - offset),
            thumb_height,
            history,
        })
    }

    /// `true` si `y` (relativa al track) cae sobre el pulgar.
    pub(crate) fn hits_thumb(&self, y: f32) -> bool {
        y >= self.thumb_top && y <= self.thumb_top + self.thumb_height
    }

    /// `display_offset` que corresponde a poner el pulgar en `thumb_top`.
    pub(crate) fn offset_for_thumb_top(&self, thumb_top: f32) -> usize {
        let max_top = self.track_height - self.thumb_height;
        if max_top <= 0.0 {
            return 0;
        }
        let ratio = 1.0 - (thumb_top / max_top).clamp(0.0, 1.0);
        (ratio * self.history as f32).round() as usize
    }
}

/// Opacidad de la barra `since` tiempo después de la última actividad.
pub(crate) fn opacity(since: Duration) -> f32 {
    if since <= HOLD {
        return 1.0;
    }
    let fading = (since - HOLD).as_secs_f32() / FADE.as_secs_f32();
    (1.0 - fading).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_history_means_no_bar() {
        assert_eq!(ScrollbarGeometry::new(100.0, 24, 0, 0, 8.0), None);
    }

    #[test]
    fn bottom_of_history_puts_the_thumb_at_the_end() {
        let bar = ScrollbarGeometry::new(100.0, 25, 75, 0, 8.0).expect("barra");
        assert_eq!(bar.thumb_height, 25.0);
        assert_eq!(bar.thumb_top, 75.0);
        let top = ScrollbarGeometry::new(100.0, 25, 75, 75, 8.0).expect("barra");
        assert_eq!(top.thumb_top, 0.0);
    }

    #[test]
    fn thumb_never_shrinks_below_the_minimum() {
        let bar = ScrollbarGeometry::new(100.0, 10, 10_000, 0, 8.0).expect("barra");
        assert_eq!(bar.thumb_height, 8.0);
    }

    #[test]
    fn dragging_maps_back_to_the_same_offset() {
        for offset in [0, 1, 30, 74, 75] {
            let bar = ScrollbarGeometry::new(100.0, 25, 75, offset, 8.0).expect("barra");
            assert_eq!(bar.offset_for_thumb_top(bar.thumb_top), offset);
        }
    }

    #[test]
    fn dragging_past_the_track_clamps() {
        let bar = ScrollbarGeometry::new(100.0, 25, 75, 10, 8.0).expect("barra");
        assert_eq!(bar.offset_for_thumb_top(-50.0), 75);
        assert_eq!(bar.offset_for_thumb_top(500.0), 0);
    }

    #[test]
    fn hit_test_covers_the_thumb_only() {
        let bar = ScrollbarGeometry::new(100.0, 25, 75, 0, 8.0).expect("barra");
        assert!(bar.hits_thumb(80.0));
        assert!(!bar.hits_thumb(10.0));
    }

    #[test]
    fn fades_after_holding() {
        assert_eq!(opacity(Duration::ZERO), 1.0);
        assert_eq!(opacity(HOLD), 1.0);
        let middle = opacity(HOLD + FADE / 2);
        assert!(middle > 0.4 && middle < 0.6);
        assert_eq!(opacity(HOLD + FADE * 2), 0.0);
    }
}
