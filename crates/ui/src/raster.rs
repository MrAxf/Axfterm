//! Imágenes de mapa de bits generadas en tiempo de ejecución (imágenes en
//! línea de la terminal), listas para `Window::paint_image`.

use crate::gpui::RenderImage;
use std::sync::Arc;

/// Crea una imagen GPUI a partir de píxeles BGRA sin premultiplicar, el
/// formato que espera el atlas de GPUI. `None` si el búfer no cuadra con el
/// tamaño.
pub fn bgra_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
    let frame = image::Frame::new(buffer);
    Some(Arc::new(RenderImage::new(vec![frame])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechaza_un_bufer_que_no_cuadra() {
        assert!(bgra_image(2, 2, vec![0; 15]).is_none());
        let image = bgra_image(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]).expect("válida");
        assert_eq!(image.as_bytes(0), Some(&[1, 2, 3, 4, 5, 6, 7, 8][..]));
    }
}
