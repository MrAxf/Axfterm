//! Geometría pura de la tira de pestañas: scroll, auto-scroll durante un
//! arrastre y el hueco de inserción bajo el puntero.
//!
//! Todo trabaja en píxeles lógicos (`f32`) y coordenadas visuales (ya con el
//! offset de scroll aplicado), sin GPUI, para poder probarlo aislado.

/// Sentido del auto-scroll de la tira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScrollDir {
    /// Hacia el principio (offset hacia 0).
    Start,
    /// Hacia el final (offset hacia `-max`).
    End,
}

impl ScrollDir {
    /// Desplazamiento con signo de `step` en este sentido.
    pub(super) fn delta(self, step: f32) -> f32 {
        match self {
            Self::Start => step,
            Self::End => -step,
        }
    }
}

/// Offset resultante de desplazar `delta`, acotado a `[-max, 0]`.
pub(super) fn scroll_by(offset: f32, max: f32, delta: f32) -> f32 {
    (offset + delta).min(0.0).max(-max.max(0.0))
}

/// Sentido del auto-scroll si el puntero está en la banda de un borde.
pub(super) fn autoscroll_dir(
    pointer_x: f32,
    left: f32,
    right: f32,
    edge: f32,
) -> Option<ScrollDir> {
    if pointer_x < left + edge {
        Some(ScrollDir::Start)
    } else if pointer_x > right - edge {
        Some(ScrollDir::End)
    } else {
        None
    }
}

/// Hueco de inserción (0..=n) bajo el puntero: cuántas pestañas tienen su
/// centro a la izquierda de él. `tabs` son los tramos `(left, right)` visuales.
pub(super) fn insert_slot(pointer_x: f32, tabs: &[(f32, f32)]) -> usize {
    tabs.iter()
        .take_while(|(left, right)| (left + right) * 0.5 < pointer_x)
        .count()
}

/// X del indicador para un hueco: centrado en el espacio entre pestañas, o
/// tras la última. `None` si no hay pestañas medidas.
pub(super) fn slot_x(slot: usize, tabs: &[(f32, f32)], gap: f32) -> Option<f32> {
    match tabs.get(slot) {
        Some((left, _)) if slot == 0 => Some(*left),
        Some((left, _)) => Some(left - gap * 0.5),
        None => tabs.last().map(|(_, right)| right + gap * 0.5),
    }
}

/// Índice real para `move_tab`, que quita la pestaña antes de insertarla: si
/// viene de la izquierda del hueco dentro del mismo panel, el hueco retrocede.
pub(super) fn adjusted_insert_index(from: Option<usize>, slot: usize) -> usize {
    match from {
        Some(from) if from < slot => slot - 1,
        _ => slot,
    }
}

/// Soltar la pestaña en uno de sus propios bordes no la mueve.
pub(super) fn is_noop(from: Option<usize>, slot: usize) -> bool {
    from.is_some_and(|from| slot == from || slot == from + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: [(f32, f32); 3] = [(0.0, 100.0), (104.0, 204.0), (208.0, 308.0)];

    #[test]
    fn scroll_by_stays_within_range() {
        assert_eq!(scroll_by(-200.0, 250.0, 100.0), -100.0);
        assert_eq!(scroll_by(-50.0, 250.0, 100.0), 0.0);
        assert_eq!(scroll_by(-200.0, 250.0, -100.0), -250.0);
        assert_eq!(scroll_by(0.0, 250.0, -100.0), -100.0);
        assert_eq!(scroll_by(-10.0, 0.0, 100.0), 0.0);
        assert_eq!(scroll_by(0.0, 0.0, -100.0), 0.0);
    }

    #[test]
    fn autoscroll_only_in_edge_bands() {
        assert_eq!(
            autoscroll_dir(5.0, 0.0, 300.0, 20.0),
            Some(ScrollDir::Start)
        );
        assert_eq!(autoscroll_dir(150.0, 0.0, 300.0, 20.0), None);
        assert_eq!(
            autoscroll_dir(295.0, 0.0, 300.0, 20.0),
            Some(ScrollDir::End)
        );
        assert_eq!(ScrollDir::Start.delta(4.0), 4.0);
        assert_eq!(ScrollDir::End.delta(4.0), -4.0);
    }

    #[test]
    fn slot_follows_tab_halves_and_gaps() {
        assert_eq!(insert_slot(-10.0, &TABS), 0);
        assert_eq!(insert_slot(30.0, &TABS), 0);
        assert_eq!(insert_slot(70.0, &TABS), 1);
        // En el hueco entre pestañas: hueco estable, sin parpadeo.
        assert_eq!(insert_slot(102.0, &TABS), 1);
        assert_eq!(insert_slot(180.0, &TABS), 2);
        assert_eq!(insert_slot(400.0, &TABS), 3);
        assert_eq!(insert_slot(10.0, &[]), 0);
    }

    #[test]
    fn indicator_sits_between_tabs() {
        assert_eq!(slot_x(0, &TABS, 4.0), Some(0.0));
        assert_eq!(slot_x(1, &TABS, 4.0), Some(102.0));
        assert_eq!(slot_x(3, &TABS, 4.0), Some(310.0));
        assert_eq!(slot_x(0, &[], 4.0), None);
    }

    #[test]
    fn insert_index_compensates_removal() {
        // Hacia la derecha en el mismo panel: el hueco retrocede uno.
        assert_eq!(adjusted_insert_index(Some(0), 3), 2);
        // Hacia la izquierda o desde otro panel: igual.
        assert_eq!(adjusted_insert_index(Some(2), 0), 0);
        assert_eq!(adjusted_insert_index(None, 2), 2);
        assert_eq!(adjusted_insert_index(Some(0), usize::MAX), usize::MAX - 1);
    }

    #[test]
    fn dropping_on_own_edges_is_a_noop() {
        assert!(is_noop(Some(1), 1));
        assert!(is_noop(Some(1), 2));
        assert!(!is_noop(Some(1), 0));
        assert!(!is_noop(Some(1), 3));
        assert!(!is_noop(None, 1));
    }
}
