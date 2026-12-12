//! Pintado de imágenes en línea (Sixel y kitty graphics).
//!
//! Cada [`ImageSpan`] es el tramo de una fila que cubre una imagen. Se pinta la
//! imagen entera en su posición (columna `col0`, `tile_row` filas por encima) y
//! GPUI la recorta a las celdas del tramo: así una imagen medio desplazada,
//! pisada por texto o cortada en el borde derecho muestra solo lo que queda.

use crate::render_state::RenderState;
use axf_ui::gpui::{Bounds, Corners, Pixels, Point, Window, point, px, size};

/// Pinta los tramos de imagen visibles de las filas `0..rows`.
pub(crate) fn paint_images(
    state: &RenderState,
    rows: usize,
    origin: Point<Pixels>,
    cell_width: Pixels,
    line_height: Pixels,
    window: &mut Window,
) {
    // Los tamaños llegan en píxeles de dispositivo.
    let scale = window.scale_factor().max(f32::EPSILON);
    for row in 0..rows.min(state.images.len()) {
        for span in &state.images[row] {
            let Some(texture) = state.textures.get(&span.id) else {
                continue;
            };
            let cells = Bounds::new(
                point(
                    origin.x + cell_width * span.start,
                    origin.y + line_height * row,
                ),
                size(cell_width * (span.end - span.start), line_height),
            );
            let top = origin.y + line_height * row - line_height * span.tile_row;
            let image = Bounds::new(
                point(origin.x + cell_width * span.col0, top),
                size(
                    px(span.width as f32 / scale),
                    px(span.height as f32 / scale),
                ),
            );
            if let Err(error) =
                window.paint_image(cells, image, Corners::default(), texture.clone(), 0, false)
            {
                tracing::warn!(%error, "no se pudo pintar una imagen en línea");
            }
        }
    }
}

/// Suelta del atlas las texturas de imágenes expulsadas.
pub(crate) fn drop_evicted(state: &mut RenderState, window: &mut Window) {
    for texture in state.dropped.drain(..) {
        if let Err(error) = window.drop_image(texture) {
            tracing::warn!(%error, "no se pudo soltar una imagen en línea");
        }
    }
}
