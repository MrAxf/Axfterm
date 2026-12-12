//! Decodificador Sixel (DEC VT340 / xterm).
//!
//! Recorre los datos dos veces: la primera mide la imagen y la segunda pinta,
//! así no hay que redimensionar el lienzo a mitad de camino. Los píxeles que
//! ningún sixel toca quedan transparentes y dejan ver el fondo de la terminal.

use super::{Decoded, MAX_PIXELS, MAX_SIDE};

/// Registros de color disponibles.
pub(crate) const REGISTERS: usize = 256;

/// Paleta inicial del VT340 (RGB en 0–100 %).
const VT340: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (20, 20, 80),
    (80, 13, 13),
    (20, 80, 20),
    (80, 20, 80),
    (20, 80, 80),
    (80, 80, 20),
    (53, 53, 53),
    (26, 26, 26),
    (33, 33, 60),
    (60, 26, 26),
    (33, 60, 33),
    (60, 33, 60),
    (33, 60, 60),
    (60, 60, 33),
    (80, 80, 80),
];

/// Operación de la gramática Sixel.
enum Op {
    /// `"Pan;Pad;Ph;Pv`: tamaño declarado.
    Raster(u32, u32),
    /// `#Pc;Pu;Px;Py;Pz`: define un color (BGRA).
    Define(usize, [u8; 4]),
    /// `#Pc`: selecciona un color.
    Select(usize),
    /// Seis píxeles verticales repetidos `count` veces.
    Sixel(u8, u32),
    /// `$`: vuelve a la columna 0.
    Return,
    /// `-`: baja a la siguiente banda de seis filas.
    NewLine,
}

/// Decodifica una imagen Sixel. `None` si está vacía o es demasiado grande.
pub(crate) fn decode(data: &[u8]) -> Option<Decoded> {
    // Primera pasada: tamaño.
    let (mut width, mut height) = (0u32, 0u32);
    let (mut x, mut band) = (0u32, 0u32);
    let mut too_big = false;
    walk(data, |op| match op {
        Op::Raster(w, h) => {
            width = width.max(w.min(MAX_SIDE));
            height = height.max(h.min(MAX_SIDE));
        }
        Op::Sixel(bits, count) => {
            x = x.saturating_add(count);
            if x > MAX_SIDE {
                too_big = true;
            }
            width = width.max(x.min(MAX_SIDE));
            if bits != 0 {
                let top = 32 - u32::from(bits).leading_zeros();
                height = height.max((band * 6 + top).min(MAX_SIDE));
            }
        }
        Op::Return => x = 0,
        Op::NewLine => {
            x = 0;
            band += 1;
            if band * 6 > MAX_SIDE {
                too_big = true;
            }
        }
        Op::Define(..) | Op::Select(_) => {}
    });
    if too_big || width == 0 || height == 0 || (width as usize) * (height as usize) > MAX_PIXELS {
        return None;
    }

    // Segunda pasada: píxeles.
    let stride = width as usize * 4;
    let mut bgra = vec![0u8; stride * height as usize];
    let mut palette = default_palette();
    let mut color = palette[0];
    let (mut x, mut band) = (0u32, 0u32);
    walk(data, |op| match op {
        Op::Raster(..) => {}
        Op::Define(index, value) => {
            palette[index] = value;
            color = value;
        }
        Op::Select(index) => color = palette[index],
        Op::Sixel(bits, count) => {
            for bit in 0..6u32 {
                if bits & (1 << bit) == 0 {
                    continue;
                }
                let y = band * 6 + bit;
                if y >= height {
                    break;
                }
                let row = y as usize * stride;
                for column in x..(x + count).min(width) {
                    let at = row + column as usize * 4;
                    bgra[at..at + 4].copy_from_slice(&color);
                }
            }
            x = x.saturating_add(count);
        }
        Op::Return => x = 0,
        Op::NewLine => {
            x = 0;
            band += 1;
        }
    });

    Some(Decoded {
        width,
        height,
        bgra,
    })
}

fn default_palette() -> [[u8; 4]; REGISTERS] {
    let mut palette = [[0, 0, 0, 0xff]; REGISTERS];
    for (index, (r, g, b)) in VT340.iter().enumerate() {
        palette[index] = rgb_percent(u32::from(*r), u32::from(*g), u32::from(*b));
    }
    palette
}

/// RGB en 0–100 % a BGRA opaco.
fn rgb_percent(r: u32, g: u32, b: u32) -> [u8; 4] {
    let scale = |value: u32| ((value.min(100) * 255 + 50) / 100) as u8;
    [scale(b), scale(g), scale(r), 0xff]
}

/// HLS de DEC (0° = azul, 120° = rojo, 240° = verde; L y S en %) a BGRA.
fn hls(hue: u32, lightness: u32, saturation: u32) -> [u8; 4] {
    let h = f64::from((hue + 240) % 360) / 360.0;
    let l = f64::from(lightness.min(100)) / 100.0;
    let s = f64::from(saturation.min(100)) / 100.0;
    if s == 0.0 {
        let gray = (l * 255.0).round() as u8;
        return [gray, gray, gray, 0xff];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f64| {
        let t = t.rem_euclid(1.0);
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [
        channel(h - 1.0 / 3.0),
        channel(h),
        channel(h + 1.0 / 3.0),
        0xff,
    ]
}

/// Recorre los datos y emite operaciones.
fn walk(data: &[u8], mut emit: impl FnMut(Op)) {
    let mut index = 0;
    let mut repeat: Option<u32> = None;
    while index < data.len() {
        let byte = data[index];
        index += 1;
        match byte {
            b'"' => {
                let (values, next) = numbers(data, index);
                index = next;
                if let [_, _, width, height, ..] = values.as_slice() {
                    emit(Op::Raster(*width, *height));
                }
            }
            b'#' => {
                let (values, next) = numbers(data, index);
                index = next;
                let Some(&register) = values.first() else {
                    continue;
                };
                let register = register as usize % REGISTERS;
                match values.as_slice() {
                    [_, 1, h, l, s, ..] => emit(Op::Define(register, hls(*h, *l, *s))),
                    [_, 2, r, g, b, ..] => emit(Op::Define(register, rgb_percent(*r, *g, *b))),
                    _ => emit(Op::Select(register)),
                }
            }
            b'!' => {
                let (values, next) = numbers(data, index);
                index = next;
                repeat = Some(values.first().copied().unwrap_or(1).max(1));
            }
            b'$' => emit(Op::Return),
            b'-' => emit(Op::NewLine),
            0x3f..=0x7e => {
                let count = repeat.take().unwrap_or(1);
                emit(Op::Sixel(byte - 0x3f, count));
            }
            _ => {}
        }
    }
}

/// Lee `n;n;n` a partir de `start`. Devuelve los números y dónde acaba.
fn numbers(data: &[u8], start: usize) -> (Vec<u32>, usize) {
    let mut values = Vec::new();
    let mut current: Option<u32> = None;
    let mut index = start;
    while index < data.len() {
        match data[index] {
            digit @ b'0'..=b'9' => {
                let value = current.unwrap_or(0);
                current = Some(
                    value
                        .saturating_mul(10)
                        .saturating_add(u32::from(digit - b'0')),
                );
            }
            b';' => values.push(current.take().unwrap_or(0)),
            _ => break,
        }
        index += 1;
    }
    if let Some(value) = current {
        values.push(value);
    }
    (values, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(image: &Decoded, x: u32, y: u32) -> [u8; 4] {
        let at = (y * image.width + x) as usize * 4;
        [
            image.bgra[at],
            image.bgra[at + 1],
            image.bgra[at + 2],
            image.bgra[at + 3],
        ]
    }

    #[test]
    fn pinta_una_banda_con_color_rgb() {
        // Rojo puro, dos columnas de seis píxeles.
        let image = decode(b"#1;2;100;0;0#1~~").expect("imagen");
        assert_eq!((image.width, image.height), (2, 6));
        assert_eq!(pixel(&image, 0, 0), [0, 0, 255, 255]);
        assert_eq!(pixel(&image, 1, 5), [0, 0, 255, 255]);
    }

    #[test]
    fn repeticion_y_nueva_banda() {
        let image = decode(b"#0;2;0;100;0!4~-!2@").expect("imagen");
        assert_eq!((image.width, image.height), (4, 7));
        assert_eq!(pixel(&image, 3, 0), [0, 255, 0, 255]);
        // `@` solo enciende el bit 0 de la segunda banda (fila 6).
        assert_eq!(pixel(&image, 1, 6), [0, 255, 0, 255]);
        assert_eq!(
            pixel(&image, 2, 6),
            [0, 0, 0, 0],
            "sin pintar = transparente"
        );
    }

    #[test]
    fn retorno_de_carro_superpone_colores() {
        let image = decode(b"#1;2;100;0;0#2;2;0;0;100#1A$#2B").expect("imagen");
        // `A` = bit 1 (fila 1, rojo); `B` = bits 0 y 1, el azul pisa.
        assert_eq!(pixel(&image, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&image, 0, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn raster_fija_el_tamano_minimo() {
        let image = decode(b"\"1;1;10;12#0~").expect("imagen");
        assert_eq!((image.width, image.height), (10, 12));
    }

    #[test]
    fn hls_de_dec_empieza_en_azul() {
        assert_eq!(hls(0, 50, 100), [255, 0, 0, 255]);
        assert_eq!(hls(120, 50, 100), [0, 0, 255, 255]);
        assert_eq!(hls(240, 50, 100), [0, 255, 0, 255]);
    }

    #[test]
    fn vacia_o_gigante_se_descarta() {
        assert!(decode(b"").is_none());
        assert!(decode(b"!99999~").is_none());
    }
}
