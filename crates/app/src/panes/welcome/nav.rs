//! Navegación por flechas entre las tarjetas: elige el vecino por su posición
//! en pantalla, así que vale para cualquier número de columnas.

use crate::panes::drop_zone::Rect;

/// Sentido de una flecha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Solape que se perdona entre tarjetas contiguas (redondeos).
const TOLERANCE: f32 = 1.0;
/// Peso del hueco lateral al cambiar de fila: por debajo de 1, la fila más
/// cercana gana a una lejana mejor alineada.
const SIDE_WEIGHT: f32 = 0.2;
/// Desempate hacia la tarjeta que empieza en la misma columna.
const DRIFT_WEIGHT: f32 = 0.01;

/// Hueco entre dos intervalos (0 si se solapan).
fn gap(a: (f32, f32), b: (f32, f32)) -> f32 {
    (b.0 - a.1).max(a.0 - b.1).max(0.0)
}

/// Índice del vecino de `from` en el sentido `direction`. Izquierda y derecha
/// no cambian de fila.
pub(super) fn neighbour(rects: &[Rect], from: usize, direction: Direction) -> Option<usize> {
    let origin = rects.get(from)?;
    let columns = |rect: &Rect| (rect.x, rect.x + rect.w);
    let rows = |rect: &Rect| (rect.y, rect.y + rect.h);
    let mut best: Option<(f32, usize)> = None;
    for (index, rect) in rects.iter().enumerate() {
        if index == from {
            continue;
        }
        let ahead = match direction {
            Direction::Up => origin.y - rows(rect).1,
            Direction::Down => rect.y - rows(origin).1,
            Direction::Left => origin.x - columns(rect).1,
            Direction::Right => rect.x - columns(origin).1,
        };
        if ahead < -TOLERANCE {
            continue;
        }
        let cost = match direction {
            Direction::Left | Direction::Right => {
                if gap(rows(origin), rows(rect)) > 0.0 {
                    continue;
                }
                ahead
            }
            Direction::Up | Direction::Down => {
                ahead
                    + gap(columns(origin), columns(rect)) * SIDE_WEIGHT
                    + (rect.x - origin.x).abs() * DRIFT_WEIGHT
            }
        };
        if best.is_none_or(|(lowest, _)| cost < lowest) {
            best = Some((cost, index));
        }
    }
    best.map(|(_, index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Botón a la derecha y, debajo, dos filas de tres columnas (la segunda
    /// con dos tarjetas).
    fn screen() -> Vec<Rect> {
        vec![
            rect(220.0, 0.0, 90.0, 40.0),
            rect(0.0, 60.0, 100.0, 40.0),
            rect(110.0, 60.0, 100.0, 40.0),
            rect(220.0, 60.0, 100.0, 40.0),
            rect(0.0, 110.0, 100.0, 40.0),
            rect(110.0, 110.0, 100.0, 40.0),
        ]
    }

    #[test]
    fn vertical_moves_keep_the_column() {
        let screen = screen();
        assert_eq!(neighbour(&screen, 0, Direction::Down), Some(3));
        assert_eq!(neighbour(&screen, 1, Direction::Down), Some(4));
        assert_eq!(neighbour(&screen, 5, Direction::Up), Some(2));
    }

    #[test]
    fn short_rows_take_the_closest_card() {
        assert_eq!(neighbour(&screen(), 3, Direction::Down), Some(5));
        assert_eq!(neighbour(&screen(), 1, Direction::Up), Some(0));
    }

    #[test]
    fn horizontal_moves_stay_in_the_row() {
        let screen = screen();
        assert_eq!(neighbour(&screen, 1, Direction::Right), Some(2));
        assert_eq!(neighbour(&screen, 3, Direction::Left), Some(2));
        assert_eq!(neighbour(&screen, 5, Direction::Right), None);
        assert_eq!(neighbour(&screen, 0, Direction::Left), None);
    }

    #[test]
    fn edges_and_unknown_origins_have_no_neighbour() {
        let screen = screen();
        assert_eq!(neighbour(&screen, 0, Direction::Up), None);
        assert_eq!(neighbour(&screen, 4, Direction::Down), None);
        assert_eq!(neighbour(&screen, 99, Direction::Down), None);
    }
}
