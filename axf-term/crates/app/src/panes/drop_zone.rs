//! Geometría pura del arrastre de pestañas.
//!
//! Soltar una pestaña sobre el cuerpo de un panel la mueve a ese panel
//! (centro) o crea un split en el borde más cercano. Sin GPUI: se prueba
//! aislado.

/// Rectángulo en coordenadas de ventana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

/// Destino de un drop sobre el cuerpo de un panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropZone {
    /// Mover al panel.
    Center,
    /// Nuevo panel a la izquierda.
    Left,
    /// Nuevo panel a la derecha.
    Right,
    /// Nuevo panel arriba.
    Top,
    /// Nuevo panel abajo.
    Bottom,
}

/// Zona bajo el puntero. `edge` es la fracción de cada borde (0..0.5) que
/// cuenta como split; dentro del margen gana el borde más cercano.
pub(crate) fn drop_zone(bounds: Rect, x: f32, y: f32, edge: f32) -> DropZone {
    if bounds.w <= 0.0 || bounds.h <= 0.0 {
        return DropZone::Center;
    }
    let edge = edge.clamp(0.0, 0.5);
    let fx = ((x - bounds.x) / bounds.w).clamp(0.0, 1.0);
    let fy = ((y - bounds.y) / bounds.h).clamp(0.0, 1.0);
    let candidates = [
        (fx, DropZone::Left),
        (1.0 - fx, DropZone::Right),
        (fy, DropZone::Top),
        (1.0 - fy, DropZone::Bottom),
    ];
    candidates
        .into_iter()
        .filter(|(distance, _)| *distance < edge)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(DropZone::Center, |(_, zone)| zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Rect = Rect {
        x: 100.0,
        y: 50.0,
        w: 400.0,
        h: 200.0,
    };

    #[test]
    fn center_and_edges() {
        assert_eq!(drop_zone(B, 300.0, 150.0, 0.25), DropZone::Center);
        assert_eq!(drop_zone(B, 110.0, 150.0, 0.25), DropZone::Left);
        assert_eq!(drop_zone(B, 490.0, 150.0, 0.25), DropZone::Right);
        assert_eq!(drop_zone(B, 300.0, 55.0, 0.25), DropZone::Top);
        assert_eq!(drop_zone(B, 300.0, 245.0, 0.25), DropZone::Bottom);
    }

    #[test]
    fn nearest_edge_wins_in_corner() {
        // 2,5 % del ancho frente a 10 % del alto: gana la izquierda.
        assert_eq!(drop_zone(B, 110.0, 70.0, 0.25), DropZone::Left);
        assert_eq!(drop_zone(B, 150.0, 52.0, 0.25), DropZone::Top);
    }

    #[test]
    fn degenerate_bounds_are_center() {
        let empty = Rect { w: 0.0, ..B };
        assert_eq!(drop_zone(empty, 0.0, 0.0, 0.25), DropZone::Center);
    }
}
