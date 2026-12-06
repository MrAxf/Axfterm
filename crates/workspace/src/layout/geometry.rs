//! Geometría normalizada del árbol de paneles.
//!
//! Proyecta cada hoja sobre el cuadrado unidad `[0, 1] x [0, 1]` usando los
//! ratios de los splits. Es geometría pura, sin píxeles: basta para navegar
//! entre paneles con el teclado (vecino por dirección) sin depender del
//! tamaño real de la ventana.

use crate::PaneId;

use super::{PaneTree, SplitAxis};

/// Tolerancia para comparar bordes calculados con `f32`.
const EPSILON: f32 = 1e-4;

/// Dirección de navegación entre paneles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Hacia la izquierda.
    Left,
    /// Hacia la derecha.
    Right,
    /// Hacia arriba.
    Up,
    /// Hacia abajo.
    Down,
}

/// Rectángulo con origen arriba a la izquierda. El layout lo usa en
/// coordenadas normalizadas (`0..=1`); la ventana, en píxeles lógicos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Borde izquierdo.
    pub x: f32,
    /// Borde superior.
    pub y: f32,
    /// Ancho.
    pub w: f32,
    /// Alto.
    pub h: f32,
}

impl Rect {
    /// Cuadrado unidad: el área completa del layout.
    pub const UNIT: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// Borde derecho.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// Borde inferior.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Divide el rectángulo según el eje y el ratio de un split.
    fn split(self, axis: SplitAxis, ratio: f32) -> (Self, Self) {
        match axis {
            SplitAxis::Horizontal => {
                let first = self.w * ratio;
                (
                    Self { w: first, ..self },
                    Self {
                        x: self.x + first,
                        w: self.w - first,
                        ..self
                    },
                )
            }
            SplitAxis::Vertical => {
                let first = self.h * ratio;
                (
                    Self { h: first, ..self },
                    Self {
                        y: self.y + first,
                        h: self.h - first,
                        ..self
                    },
                )
            }
        }
    }
}

impl PaneTree {
    /// Rectángulo normalizado de cada hoja, en orden de lectura.
    pub fn leaf_rects(&self) -> Vec<(PaneId, Rect)> {
        let mut rects = Vec::new();
        self.collect_rects(Rect::UNIT, &mut rects);
        rects
    }

    fn collect_rects(&self, bounds: Rect, rects: &mut Vec<(PaneId, Rect)>) {
        match self {
            Self::Leaf(id) => rects.push((*id, bounds)),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (first_bounds, second_bounds) = bounds.split(*axis, *ratio);
                first.collect_rects(first_bounds, rects);
                second.collect_rects(second_bounds, rects);
            }
        }
    }

    /// Panel vecino de `pane` en la dirección pedida.
    ///
    /// Candidatos: hojas situadas por completo en esa dirección y que solapan
    /// con `pane` en el eje perpendicular. Gana la más cercana; a igual
    /// distancia, la de mayor solape y, si persiste el empate, la primera en
    /// orden de lectura. `None` si `pane` no existe o no hay vecino.
    pub fn neighbor(&self, pane: PaneId, direction: Direction) -> Option<PaneId> {
        let rects = self.leaf_rects();
        let source = rects.iter().find(|(id, _)| *id == pane)?.1;
        let candidates: Vec<(PaneId, f32, f32)> = rects
            .iter()
            .filter(|(id, _)| *id != pane)
            .filter_map(|(id, rect)| {
                let (gap, overlap) = match direction {
                    Direction::Right => (
                        rect.x - source.right(),
                        overlap(source.y, source.bottom(), rect.y, rect.bottom()),
                    ),
                    Direction::Left => (
                        source.x - rect.right(),
                        overlap(source.y, source.bottom(), rect.y, rect.bottom()),
                    ),
                    Direction::Down => (
                        rect.y - source.bottom(),
                        overlap(source.x, source.right(), rect.x, rect.right()),
                    ),
                    Direction::Up => (
                        source.y - rect.bottom(),
                        overlap(source.x, source.right(), rect.x, rect.right()),
                    ),
                };
                (gap >= -EPSILON && overlap > EPSILON).then_some((*id, gap, overlap))
            })
            .collect();
        let nearest = candidates
            .iter()
            .map(|(_, gap, _)| *gap)
            .min_by(f32::total_cmp)?;
        candidates
            .into_iter()
            .filter(|(_, gap, _)| *gap - nearest <= EPSILON)
            .fold(None, |best: Option<(PaneId, f32)>, (id, _, overlap)| {
                match best {
                    // Solo un solape claramente mayor desplaza al primero.
                    Some((_, best_overlap)) if overlap <= best_overlap + EPSILON => best,
                    _ => Some((id, overlap)),
                }
            })
            .map(|(id, _)| id)
    }
}

/// Longitud del solape entre los intervalos `[a0, a1]` y `[b0, b1]`.
fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(value: u64) -> PaneId {
        PaneId::new(value)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < EPSILON
    }

    #[test]
    fn single_leaf_covers_the_unit_square_and_has_no_neighbors() {
        let tree = PaneTree::leaf(pane(1));
        assert_eq!(tree.leaf_rects(), vec![(pane(1), Rect::UNIT)]);
        for direction in [
            Direction::Left,
            Direction::Right,
            Direction::Up,
            Direction::Down,
        ] {
            assert_eq!(tree.neighbor(pane(1), direction), None);
        }
        assert_eq!(tree.neighbor(pane(9), Direction::Left), None);
    }

    #[test]
    fn leaf_rects_follow_axes_and_ratios() {
        // a | (b / c) con el primer split al 30 % y el segundo al 25 %.
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Horizontal, 0.3));
        assert!(tree.split(pane(2), pane(3), SplitAxis::Vertical, 0.25));
        let rects = tree.leaf_rects();
        assert_eq!(rects.len(), 3);
        let (_, a) = rects[0];
        let (_, b) = rects[1];
        let (_, c) = rects[2];
        assert!(close(a.w, 0.3) && close(a.h, 1.0));
        assert!(close(b.x, 0.3) && close(b.w, 0.7) && close(b.h, 0.25));
        assert!(close(c.y, 0.25) && close(c.h, 0.75) && close(c.bottom(), 1.0));
        let area: f32 = rects.iter().map(|(_, rect)| rect.w * rect.h).sum();
        assert!(close(area, 1.0));
    }

    #[test]
    fn horizontal_neighbors_are_left_and_right_only() {
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Horizontal, 0.5));
        assert_eq!(tree.neighbor(pane(1), Direction::Right), Some(pane(2)));
        assert_eq!(tree.neighbor(pane(2), Direction::Left), Some(pane(1)));
        assert_eq!(tree.neighbor(pane(1), Direction::Left), None);
        assert_eq!(tree.neighbor(pane(1), Direction::Up), None);
        assert_eq!(tree.neighbor(pane(1), Direction::Down), None);
    }

    #[test]
    fn nearest_neighbor_wins_over_farther_ones() {
        // a | b | c: desde `a` hacia la derecha se llega a `b`, no a `c`.
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Horizontal, 0.33));
        assert!(tree.split(pane(2), pane(3), SplitAxis::Horizontal, 0.5));
        assert_eq!(tree.neighbor(pane(1), Direction::Right), Some(pane(2)));
        assert_eq!(tree.neighbor(pane(3), Direction::Left), Some(pane(2)));
    }

    #[test]
    fn ties_go_to_the_first_leaf_and_vertical_moves_stay_in_column() {
        // a | (b / c): `b` y `c` solapan igual con `a`.
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Horizontal, 0.5));
        assert!(tree.split(pane(2), pane(3), SplitAxis::Vertical, 0.5));
        assert_eq!(tree.neighbor(pane(1), Direction::Right), Some(pane(2)));
        assert_eq!(tree.neighbor(pane(3), Direction::Left), Some(pane(1)));
        assert_eq!(tree.neighbor(pane(2), Direction::Down), Some(pane(3)));
        assert_eq!(tree.neighbor(pane(3), Direction::Up), Some(pane(2)));
        assert_eq!(tree.neighbor(pane(1), Direction::Down), None);
    }

    #[test]
    fn larger_overlap_wins_at_equal_distance() {
        // (a / b) | c con `a` ocupando el 30 % superior: desde `c` hacia la
        // izquierda gana `b`, que solapa un 70 %.
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(3), SplitAxis::Horizontal, 0.5));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Vertical, 0.3));
        assert_eq!(tree.neighbor(pane(3), Direction::Left), Some(pane(2)));
    }

    #[test]
    fn misaligned_grid_uses_perpendicular_overlap() {
        // (a | b) / (c | d): fila superior al 50 %, inferior al 70 %.
        let mut tree = PaneTree::leaf(pane(1));
        assert!(tree.split(pane(1), pane(3), SplitAxis::Vertical, 0.5));
        assert!(tree.split(pane(1), pane(2), SplitAxis::Horizontal, 0.5));
        assert!(tree.split(pane(3), pane(4), SplitAxis::Horizontal, 0.7));
        // `b` (0,5..1) solapa 0,2 con `c` (0..0,7) y 0,3 con `d` (0,7..1).
        assert_eq!(tree.neighbor(pane(2), Direction::Down), Some(pane(4)));
        // `c` (0..0,7) solapa 0,5 con `a` y 0,2 con `b`.
        assert_eq!(tree.neighbor(pane(3), Direction::Up), Some(pane(1)));
        assert_eq!(tree.neighbor(pane(4), Direction::Left), Some(pane(3)));
        assert_eq!(tree.neighbor(pane(4), Direction::Up), Some(pane(2)));
    }
}
