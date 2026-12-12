//! Decodificación de cargas kitty: base64, zlib, PNG y RGB(A) crudo a BGRA.

use super::{Decoded, MAX_PIXELS, MAX_SIDE};
use base64::Engine as _;
use std::io::Read as _;

/// Error de decodificación, con el código que espera kitty.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DecodeError {
    /// `EINVAL`, `ENODATA`, `EFBIG`...
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl DecodeError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Base64 estándar; tolera relleno ausente y saltos de línea.
pub(crate) fn base64(payload: &[u8]) -> Result<Vec<u8>, DecodeError> {
    let clean: Vec<u8> = payload
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=')
        .collect();
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(&clean)
        .map_err(|error| DecodeError::new("EINVAL", format!("base64 no válido: {error}")))
}

/// Descomprime zlib con un tope de salida.
pub(crate) fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, DecodeError> {
    let mut output = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .take(limit as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|error| DecodeError::new("EINVAL", format!("zlib no válido: {error}")))?;
    if output.len() > limit {
        return Err(DecodeError::new(
            "EFBIG",
            "imagen descomprimida demasiado grande",
        ));
    }
    Ok(output)
}

/// Comprueba el tamaño antes de reservar memoria.
pub(crate) fn check_size(width: u32, height: u32) -> Result<(), DecodeError> {
    if width == 0 || height == 0 {
        return Err(DecodeError::new("EINVAL", "tamaño de imagen vacío"));
    }
    if width > MAX_SIDE || height > MAX_SIDE || (width as usize) * (height as usize) > MAX_PIXELS {
        return Err(DecodeError::new("EFBIG", "imagen demasiado grande"));
    }
    Ok(())
}

/// RGB o RGBA crudo (`channels` = 3 o 4) a BGRA.
pub(crate) fn raw(
    data: &[u8],
    width: u32,
    height: u32,
    channels: usize,
) -> Result<Decoded, DecodeError> {
    check_size(width, height)?;
    let pixels = width as usize * height as usize;
    if data.len() < pixels * channels {
        return Err(DecodeError::new("ENODATA", "faltan datos de imagen"));
    }
    let mut bgra = Vec::with_capacity(pixels * 4);
    for pixel in data.chunks_exact(channels).take(pixels) {
        let alpha = if channels == 4 { pixel[3] } else { 0xff };
        bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], alpha]);
    }
    Ok(Decoded {
        width,
        height,
        bgra,
    })
}

/// PNG a BGRA (8 bits por canal; paletas, gris y 16 bits se expanden).
pub(crate) fn png(data: &[u8]) -> Result<Decoded, DecodeError> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|error| DecodeError::new("EBADPNG", error.to_string()))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    check_size(width, height)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| DecodeError::new("EFBIG", "imagen demasiado grande"))?;
    let mut buffer = vec![0; size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|error| DecodeError::new("EBADPNG", error.to_string()))?;
    buffer.truncate(frame.buffer_size());
    let pixels = width as usize * height as usize;
    let mut bgra = Vec::with_capacity(pixels * 4);
    match frame.color_type {
        png::ColorType::Rgba => {
            for pixel in buffer.chunks_exact(4) {
                bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        png::ColorType::Rgb => {
            for pixel in buffer.chunks_exact(3) {
                bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 0xff]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for pixel in buffer.chunks_exact(2) {
                bgra.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &gray in &buffer {
                bgra.extend_from_slice(&[gray, gray, gray, 0xff]);
            }
        }
        png::ColorType::Indexed => {
            return Err(DecodeError::new("EBADPNG", "paleta sin expandir"));
        }
    }
    if bgra.len() < pixels * 4 {
        return Err(DecodeError::new("ENODATA", "PNG incompleto"));
    }
    bgra.truncate(pixels * 4);
    Ok(Decoded {
        width,
        height,
        bgra,
    })
}

/// Recorta un rectángulo de una imagen BGRA. Fuera de rango, se ajusta.
pub(crate) fn crop(image: Decoded, x: u32, y: u32, width: u32, height: u32) -> Decoded {
    let x = x.min(image.width.saturating_sub(1));
    let y = y.min(image.height.saturating_sub(1));
    let width = if width == 0 {
        image.width - x
    } else {
        width.min(image.width - x)
    };
    let height = if height == 0 {
        image.height - y
    } else {
        height.min(image.height - y)
    };
    if (x, y, width, height) == (0, 0, image.width, image.height) {
        return image;
    }
    let stride = image.width as usize * 4;
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for row in y..y + height {
        let start = row as usize * stride + x as usize * 4;
        bgra.extend_from_slice(&image.bgra[start..start + width as usize * 4]);
    }
    Decoded {
        width,
        height,
        bgra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_sin_relleno_y_con_saltos() {
        assert_eq!(base64(b"QUJD").expect("válido"), b"ABC");
        assert_eq!(base64(b"QUI=").expect("válido"), b"AB");
        assert_eq!(base64(b"QU\nI").expect("válido"), b"AB");
        assert!(base64(b"Q!!").is_err());
    }

    #[test]
    fn rgb_crudo_pasa_a_bgra_opaco() {
        let image = raw(&[1, 2, 3, 4, 5, 6], 2, 1, 3).expect("válido");
        assert_eq!(image.bgra, vec![3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn faltan_datos() {
        let error = raw(&[1, 2, 3], 2, 1, 3).expect_err("error");
        assert_eq!(error.code, "ENODATA");
    }

    #[test]
    fn zlib_ida_y_vuelta_con_tope() {
        use std::io::Write as _;
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&[7; 1000]).expect("escribe");
        let compressed = encoder.finish().expect("cierra");
        assert_eq!(inflate(&compressed, 1000).expect("cabe"), vec![7; 1000]);
        assert_eq!(
            inflate(&compressed, 999).expect_err("no cabe").code,
            "EFBIG"
        );
    }

    #[test]
    fn png_rgba_pasa_a_bgra() {
        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("cabecera");
            writer
                .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
                .expect("datos");
        }
        let image = png(&encoded).expect("válido");
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.bgra, vec![0, 0, 255, 255, 255, 0, 0, 128]);
    }

    #[test]
    fn recorte() {
        let image = raw(&[0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3], 2, 2, 3).expect("válido");
        let cropped = crop(image, 1, 1, 0, 0);
        assert_eq!((cropped.width, cropped.height), (1, 1));
        assert_eq!(cropped.bgra, vec![3, 3, 3, 255]);
    }
}
