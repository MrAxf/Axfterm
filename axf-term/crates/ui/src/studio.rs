//! Captura de la ventana a PNG para Axfterm Studio.
//!
//! Solo existe con la feature `studio`: necesita `gpui/test-support`
//! (`Window::render_to_image`), que nunca entra en una build de release.

use std::io::BufWriter;
use std::path::Path;

use crate::gpui::{App, Window};

/// Pinta un frame nuevo y lo guarda como PNG en `path` (escritura atómica).
///
/// Devuelve el tamaño físico de la imagen.
pub fn capture_png(window: &mut Window, cx: &mut App, path: &Path) -> anyhow::Result<(u32, u32)> {
    window.refresh();
    let _ = window.draw(cx);
    let image = window.render_to_image()?;
    let (width, height) = image.dimensions();
    anyhow::ensure!(width > 0 && height > 0, "captura vacía");
    let pixels = image.into_raw();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("png.tmp.{}", std::process::id()));
    {
        let file = std::fs::File::create(&temporary)?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
    }
    let _ = std::fs::remove_file(path);
    std::fs::rename(&temporary, path)?;
    Ok((width, height))
}
