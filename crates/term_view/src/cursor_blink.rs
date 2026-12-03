//! Parpadeo del cursor: máquina pura que la vista hace avanzar con un
//! temporizador en el hilo de UI.
//!
//! - Sin foco (o con la ventana inactiva) el cursor no parpadea: queda fijo y
//!   la vista lo pinta hueco.
//! - Al escribir o al recibir salida, el cursor se muestra y se mantiene fijo
//!   durante un periodo antes de volver a parpadear.

use std::time::{Duration, Instant};

/// Periodo del temporizador cuando el parpadeo está desactivado: solo sirve
/// para enterarse de que se activó en caliente.
const IDLE_PERIOD: Duration = Duration::from_millis(500);

/// Estado del parpadeo.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CursorBlink {
    /// Medio periodo; `None` = parpadeo desactivado.
    interval: Option<Duration>,
    visible: bool,
    /// Hasta cuándo el cursor queda fijo tras una actividad.
    rest_until: Option<Instant>,
}

impl CursorBlink {
    pub(crate) fn new(interval: Option<Duration>) -> Self {
        Self {
            interval,
            visible: true,
            rest_until: None,
        }
    }

    /// Cambia el periodo (config en caliente) y deja el cursor visible.
    pub(crate) fn set_interval(&mut self, interval: Option<Duration>) {
        self.interval = interval;
        self.visible = true;
    }

    /// Periodo con el que debe dormir el temporizador.
    pub(crate) fn period(&self) -> Duration {
        self.interval.unwrap_or(IDLE_PERIOD)
    }

    /// Actividad (tecla o salida): cursor visible y fijo un periodo.
    pub(crate) fn reset(&mut self, now: Instant) {
        self.visible = true;
        self.rest_until = self.interval.map(|interval| now + interval);
    }

    /// Avanza un paso. `active` = terminal enfocada en una ventana activa.
    /// Devuelve `true` si la visibilidad cambió y hay que repintar.
    pub(crate) fn tick(&mut self, now: Instant, active: bool) -> bool {
        let resting = self.rest_until.is_some_and(|until| now < until);
        let next = match self.interval {
            Some(_) if active && !resting => !self.visible,
            _ => true,
        };
        let changed = next != self.visible;
        self.visible = next;
        changed
    }

    /// `true` si el cursor debe pintarse en este frame.
    pub(crate) fn visible(&self) -> bool {
        self.visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Duration = Duration::from_millis(530);

    #[test]
    fn blinks_while_focused() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(Some(HALF));
        assert!(blink.tick(start, true));
        assert!(!blink.visible());
        assert!(blink.tick(start + HALF, true));
        assert!(blink.visible());
    }

    #[test]
    fn stays_visible_without_focus() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(Some(HALF));
        blink.tick(start, true);
        assert!(!blink.visible());
        assert!(blink.tick(start + HALF, false));
        assert!(blink.visible());
        assert!(!blink.tick(start + HALF * 2, false));
        assert!(blink.visible());
    }

    #[test]
    fn activity_keeps_the_cursor_solid_for_a_period() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(Some(HALF));
        blink.tick(start, true);
        blink.reset(start);
        assert!(blink.visible());
        assert!(!blink.tick(start + HALF / 2, true));
        assert!(blink.visible());
        assert!(blink.tick(start + HALF, true));
        assert!(!blink.visible());
    }

    #[test]
    fn disabled_never_hides() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(None);
        for step in 0..4 {
            assert!(!blink.tick(start + HALF * step, true));
            assert!(blink.visible());
        }
        assert_eq!(blink.period(), IDLE_PERIOD);
    }

    #[test]
    fn disabling_shows_the_cursor() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(Some(HALF));
        blink.tick(start, true);
        blink.set_interval(None);
        assert!(blink.visible());
    }
}
