//! Caracteres de dibujo de cajas (U+2500–U+257F) pintados como quads.
//!
//! Con la fuente, `│ ║ ┃` no siempre ocupan exactamente la altura de la fila
//! (fallback, `line_height` mayor que el natural, origen en y fraccionaria con
//! antialiasing) y queda una línea fina entre filas en tablas y bordes de las
//! TUIs. Como quads, cada brazo llega al borde de la celda calculado igual que
//! en la celda vecina, y el centro y el grosor se ajustan al píxel del
//! dispositivo para que las líneas queden nítidas y alineadas.
//!
//! Las diagonales (`╱ ╲ ╳`) siguen saliendo de la fuente.

/// Grosor de un brazo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Weight {
    None,
    Light,
    Heavy,
    Double,
}

/// Cómo se dibuja un carácter de caja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BoxGlyph {
    /// Brazos `[arriba, derecha, abajo, izquierda]` desde el centro.
    Lines([Weight; 4]),
    /// Línea recta discontinua de `dashes` trazos.
    Dashed {
        vertical: bool,
        heavy: bool,
        dashes: u8,
    },
    /// Esquina redondeada ligera: brazo vertical hacia abajo (`down`) o
    /// arriba, y horizontal hacia la derecha (`right`) o la izquierda.
    Arc { down: bool, right: bool },
}

use Weight::{Double as D, Heavy as H, Light as L, None as N};

const UP: usize = 0;
const RIGHT: usize = 1;
const DOWN: usize = 2;
const LEFT: usize = 3;

const FIRST: u32 = 0x2500;

const fn lines(up: Weight, right: Weight, down: Weight, left: Weight) -> Option<BoxGlyph> {
    Some(BoxGlyph::Lines([up, right, down, left]))
}

const fn dashed(vertical: bool, heavy: bool, dashes: u8) -> Option<BoxGlyph> {
    Some(BoxGlyph::Dashed {
        vertical,
        heavy,
        dashes,
    })
}

const fn arc(down: bool, right: bool) -> Option<BoxGlyph> {
    Some(BoxGlyph::Arc { down, right })
}

/// Tabla indexada por `ch - U+2500`; brazos en orden arriba, derecha, abajo,
/// izquierda.
const TABLE: [Option<BoxGlyph>; 128] = [
    lines(N, L, N, L),       // ─
    lines(N, H, N, H),       // ━
    lines(L, N, L, N),       // │
    lines(H, N, H, N),       // ┃
    dashed(false, false, 3), // ┄
    dashed(false, true, 3),  // ┅
    dashed(true, false, 3),  // ┆
    dashed(true, true, 3),   // ┇
    dashed(false, false, 4), // ┈
    dashed(false, true, 4),  // ┉
    dashed(true, false, 4),  // ┊
    dashed(true, true, 4),   // ┋
    lines(N, L, L, N),       // ┌
    lines(N, H, L, N),       // ┍
    lines(N, L, H, N),       // ┎
    lines(N, H, H, N),       // ┏
    lines(N, N, L, L),       // ┐
    lines(N, N, L, H),       // ┑
    lines(N, N, H, L),       // ┒
    lines(N, N, H, H),       // ┓
    lines(L, L, N, N),       // └
    lines(L, H, N, N),       // ┕
    lines(H, L, N, N),       // ┖
    lines(H, H, N, N),       // ┗
    lines(L, N, N, L),       // ┘
    lines(L, N, N, H),       // ┙
    lines(H, N, N, L),       // ┚
    lines(H, N, N, H),       // ┛
    lines(L, L, L, N),       // ├
    lines(L, H, L, N),       // ┝
    lines(H, L, L, N),       // ┞
    lines(L, L, H, N),       // ┟
    lines(H, L, H, N),       // ┠
    lines(H, H, L, N),       // ┡
    lines(L, H, H, N),       // ┢
    lines(H, H, H, N),       // ┣
    lines(L, N, L, L),       // ┤
    lines(L, N, L, H),       // ┥
    lines(H, N, L, L),       // ┦
    lines(L, N, H, L),       // ┧
    lines(H, N, H, L),       // ┨
    lines(H, N, L, H),       // ┩
    lines(L, N, H, H),       // ┪
    lines(H, N, H, H),       // ┫
    lines(N, L, L, L),       // ┬
    lines(N, L, L, H),       // ┭
    lines(N, H, L, L),       // ┮
    lines(N, H, L, H),       // ┯
    lines(N, L, H, L),       // ┰
    lines(N, L, H, H),       // ┱
    lines(N, H, H, L),       // ┲
    lines(N, H, H, H),       // ┳
    lines(L, L, N, L),       // ┴
    lines(L, L, N, H),       // ┵
    lines(L, H, N, L),       // ┶
    lines(L, H, N, H),       // ┷
    lines(H, L, N, L),       // ┸
    lines(H, L, N, H),       // ┹
    lines(H, H, N, L),       // ┺
    lines(H, H, N, H),       // ┻
    lines(L, L, L, L),       // ┼
    lines(L, L, L, H),       // ┽
    lines(L, H, L, L),       // ┾
    lines(L, H, L, H),       // ┿
    lines(H, L, L, L),       // ╀
    lines(L, L, H, L),       // ╁
    lines(H, L, H, L),       // ╂
    lines(H, L, L, H),       // ╃
    lines(H, H, L, L),       // ╄
    lines(L, L, H, H),       // ╅
    lines(L, H, H, L),       // ╆
    lines(H, H, L, H),       // ╇
    lines(L, H, H, H),       // ╈
    lines(H, L, H, H),       // ╉
    lines(H, H, H, L),       // ╊
    lines(H, H, H, H),       // ╋
    dashed(false, false, 2), // ╌
    dashed(false, true, 2),  // ╍
    dashed(true, false, 2),  // ╎
    dashed(true, true, 2),   // ╏
    lines(N, D, N, D),       // ═
    lines(D, N, D, N),       // ║
    lines(N, D, L, N),       // ╒
    lines(N, L, D, N),       // ╓
    lines(N, D, D, N),       // ╔
    lines(N, N, L, D),       // ╕
    lines(N, N, D, L),       // ╖
    lines(N, N, D, D),       // ╗
    lines(L, D, N, N),       // ╘
    lines(D, L, N, N),       // ╙
    lines(D, D, N, N),       // ╚
    lines(L, N, N, D),       // ╛
    lines(D, N, N, L),       // ╜
    lines(D, N, N, D),       // ╝
    lines(L, D, L, N),       // ╞
    lines(D, L, D, N),       // ╟
    lines(D, D, D, N),       // ╠
    lines(L, N, L, D),       // ╡
    lines(D, N, D, L),       // ╢
    lines(D, N, D, D),       // ╣
    lines(N, D, L, D),       // ╤
    lines(N, L, D, L),       // ╥
    lines(N, D, D, D),       // ╦
    lines(L, D, N, D),       // ╧
    lines(D, L, N, L),       // ╨
    lines(D, D, N, D),       // ╩
    lines(L, D, L, D),       // ╪
    lines(D, L, D, L),       // ╫
    lines(D, D, D, D),       // ╬
    arc(true, true),         // ╭
    arc(true, false),        // ╮
    arc(false, false),       // ╯
    arc(false, true),        // ╰
    None,                    // ╱
    None,                    // ╲
    None,                    // ╳
    lines(N, N, N, L),       // ╴
    lines(L, N, N, N),       // ╵
    lines(N, L, N, N),       // ╶
    lines(N, N, L, N),       // ╷
    lines(N, N, N, H),       // ╸
    lines(H, N, N, N),       // ╹
    lines(N, H, N, N),       // ╺
    lines(N, N, H, N),       // ╻
    lines(N, H, N, L),       // ╼
    lines(L, N, H, N),       // ╽
    lines(N, L, N, H),       // ╾
    lines(H, N, L, N),       // ╿
];

/// Geometría de `ch` si es un carácter de caja que se dibuja; `None` para el
/// resto (diagonales incluidas).
pub(super) fn box_glyph(ch: char) -> Option<BoxGlyph> {
    let index = (ch as u32).checked_sub(FIRST)?;
    TABLE.get(index as usize).copied().flatten()
}

/// Rectángulo `[x0, y0, x1, y1]` en píxeles lógicos.
pub(super) type Rect = [f32; 4];

/// Celda en píxeles lógicos absolutos y factor de escala del dispositivo.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) right: f32,
    pub(super) bottom: f32,
    pub(super) scale: f32,
}

/// Cuarto de circunferencia de una esquina redondeada, sobre la línea central
/// del trazo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ArcStroke {
    pub(super) start: [f32; 2],
    pub(super) end: [f32; 2],
    pub(super) radius: f32,
    /// Sentido horario en pantalla (flag `sweep` de SVG).
    pub(super) sweep: bool,
    pub(super) width: f32,
}

impl Cell {
    fn snap(&self, value: f32) -> f32 {
        (value * self.scale).round() / self.scale
    }

    /// Grosor ligero: un octavo del ancho de celda, mínimo un píxel físico.
    fn light(&self) -> f32 {
        self.snap((self.right - self.left) / 8.0)
            .max(1.0 / self.scale)
    }

    fn center_x(&self) -> f32 {
        self.snap((self.left + self.right) / 2.0)
    }

    fn center_y(&self) -> f32 {
        self.snap((self.top + self.bottom) / 2.0)
    }

    /// Bandas transversales de un trazo de `weight` centrado en `center`, en
    /// orden ascendente (para el doble, la de menor coordenada primero).
    fn bands(&self, weight: Weight, center: f32) -> Bands {
        let light = self.light();
        match weight {
            Weight::None => Bands::default(),
            Weight::Light => {
                let start = self.snap(center - light / 2.0);
                Bands::one(start, start + light)
            }
            Weight::Heavy => {
                let start = self.snap(center - light);
                Bands::one(start, start + light * 2.0)
            }
            Weight::Double => {
                let gap = self.snap(center - light / 2.0);
                Bands {
                    bands: [(gap - light, gap), (gap + light, gap + light * 2.0)],
                    len: 2,
                }
            }
        }
    }
}

/// Hasta dos bandas transversales `(inicio, fin)`.
#[derive(Clone, Copy, Debug, Default)]
struct Bands {
    bands: [(f32, f32); 2],
    len: usize,
}

impl Bands {
    fn one(start: f32, end: f32) -> Self {
        Self {
            bands: [(start, end), (0.0, 0.0)],
            len: 1,
        }
    }

    fn iter(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.bands.iter().copied().take(self.len)
    }

    fn extent(&self) -> Option<(f32, f32)> {
        let first = self.bands.first().filter(|_| self.len > 0)?;
        let last = self.bands.get(self.len - 1)?;
        Some((first.0, last.1))
    }
}

/// Rectángulos de un glifo de brazos rectos.
///
/// Cada brazo va del borde de la celda hacia el centro y se alarga o recorta
/// según los brazos perpendiculares para cerrar esquinas, tes y cruces; en
/// los dobles, la línea interior de una esquina se recorta y la exterior la
/// rodea.
pub(super) fn line_rects(arms: [Weight; 4], cell: Cell, mut emit: impl FnMut(Rect)) {
    let light = cell.light();
    let (cx, cy) = (cell.center_x(), cell.center_y());
    for (direction, &weight) in arms.iter().enumerate() {
        if weight == Weight::None {
            continue;
        }
        let vertical = direction == UP || direction == DOWN;
        // Coordenadas a lo largo del brazo y transversales.
        let (center_along, center_across) = if vertical { (cy, cx) } else { (cx, cy) };
        let (edge, edge_is_min) = match direction {
            UP => (cell.top, true),
            DOWN => (cell.bottom, false),
            LEFT => (cell.left, true),
            _ => (cell.right, false),
        };
        // Brazos perpendiculares, del lado de menor coordenada al de mayor.
        let sides = if vertical { [LEFT, RIGHT] } else { [UP, DOWN] };
        let side_weights = sides.map(|side| arms[side]);
        let perpendicular = side_weights
            .iter()
            .filter_map(|&side| cell.bands(side, center_along).extent())
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        let opposite = arms[(direction + 2) % 4] != Weight::None;

        // Fin del brazo: más allá del centro (cubriendo el perpendicular),
        // en el centro o tocando la línea cercana de un perpendicular doble.
        let far = |(min, max): (f32, f32)| if edge_is_min { max } else { min };
        let near_touch = |(min, max): (f32, f32)| {
            if edge_is_min {
                min + light
            } else {
                max - light
            }
        };

        for (index, band) in cell.bands(weight, center_across).iter().enumerate() {
            let end = match perpendicular {
                None => center_along,
                Some(extent) if weight == Weight::Double => match side_weights[index.min(1)] {
                    Weight::None if opposite => center_along,
                    Weight::None => far(extent),
                    Weight::Double => near_touch(extent),
                    _ => far(extent),
                },
                Some(_) if opposite => center_along,
                Some(extent)
                    if side_weights.iter().all(|&side| side != Weight::None)
                        && side_weights.contains(&Weight::Double) =>
                {
                    near_touch(extent)
                }
                Some(extent) => far(extent),
            };
            let (start, stop) = (edge.min(end), edge.max(end));
            if stop <= start {
                continue;
            }
            emit(if vertical {
                [band.0, start, band.1, stop]
            } else {
                [start, band.0, stop, band.1]
            });
        }
    }
}

/// Rectángulos de una línea discontinua de `dashes` trazos.
pub(super) fn dashed_rects(
    vertical: bool,
    heavy: bool,
    dashes: u8,
    cell: Cell,
    mut emit: impl FnMut(Rect),
) {
    let weight = if heavy { Weight::Heavy } else { Weight::Light };
    let (across, from, to) = if vertical {
        (cell.center_x(), cell.top, cell.bottom)
    } else {
        (cell.center_y(), cell.left, cell.right)
    };
    let Some(band) = cell.bands(weight, across).extent() else {
        return;
    };
    let count = f32::from(dashes.max(1));
    let step = (to - from) / count;
    let gap = step * 0.4;
    for index in 0..dashes.max(1) {
        let start = from + step * f32::from(index) + gap / 2.0;
        let stop = start + step - gap;
        emit(if vertical {
            [band.0, start, band.1, stop]
        } else {
            [start, band.0, stop, band.1]
        });
    }
}

/// Tramos rectos y arco de una esquina redondeada.
pub(super) fn arc_shape(
    down: bool,
    right: bool,
    cell: Cell,
    mut emit: impl FnMut(Rect),
) -> ArcStroke {
    let light = cell.light();
    let vertical_band = cell
        .bands(Weight::Light, cell.center_x())
        .extent()
        .unwrap_or((cell.center_x(), cell.center_x() + light));
    let horizontal_band = cell
        .bands(Weight::Light, cell.center_y())
        .extent()
        .unwrap_or((cell.center_y(), cell.center_y() + light));
    // Línea central de cada trazo.
    let line_x = (vertical_band.0 + vertical_band.1) / 2.0;
    let line_y = (horizontal_band.0 + horizontal_band.1) / 2.0;
    let (edge_x, sign_x) = if right {
        (cell.right, 1.0)
    } else {
        (cell.left, -1.0)
    };
    let (edge_y, sign_y) = if down {
        (cell.bottom, 1.0)
    } else {
        (cell.top, -1.0)
    };
    let radius = (edge_x - line_x).abs().min((edge_y - line_y).abs());

    let arc_y = line_y + sign_y * radius;
    let (y0, y1) = (arc_y.min(edge_y), arc_y.max(edge_y));
    if y1 > y0 {
        emit([vertical_band.0, y0, vertical_band.1, y1]);
    }
    let arc_x = line_x + sign_x * radius;
    let (x0, x1) = (arc_x.min(edge_x), arc_x.max(edge_x));
    if x1 > x0 {
        emit([x0, horizontal_band.0, x1, horizontal_band.1]);
    }

    ArcStroke {
        start: [line_x, arc_y],
        end: [arc_x, line_y],
        radius,
        // Producto vectorial de (inicio - centro) y (fin - centro) en
        // coordenadas con y hacia abajo: positivo = horario.
        sweep: sign_x * sign_y > 0.0,
        width: light,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(ch: char) -> BoxGlyph {
        box_glyph(ch).unwrap_or_else(|| panic!("{ch:?} debería ser de caja"))
    }

    fn cell(column: usize, row: usize) -> Cell {
        // Medidas fraccionarias a propósito, como las de una fuente real.
        let (width, height) = (8.43_f32, 18.71_f32);
        let (x, y) = (3.3_f32, 41.7_f32);
        Cell {
            left: x + width * column as f32,
            top: y + height * row as f32,
            right: x + width * (column as f32 + 1.0),
            bottom: y + height * (row as f32 + 1.0),
            scale: 1.25,
        }
    }

    fn rects(ch: char, cell: Cell) -> Vec<Rect> {
        let mut out = Vec::new();
        match glyph(ch) {
            BoxGlyph::Lines(arms) => line_rects(arms, cell, |rect| out.push(rect)),
            BoxGlyph::Dashed {
                vertical,
                heavy,
                dashes,
            } => dashed_rects(vertical, heavy, dashes, cell, |rect| out.push(rect)),
            BoxGlyph::Arc { down, right } => {
                arc_shape(down, right, cell, |rect| out.push(rect));
            }
        }
        out
    }

    #[test]
    fn cubre_el_rango_salvo_diagonales() {
        for code in 0x2500..=0x257F {
            let ch = char::from_u32(code).unwrap_or(' ');
            let diagonal = matches!(ch, '╱' | '╲' | '╳');
            assert_eq!(box_glyph(ch).is_none(), diagonal, "{ch:?}");
        }
        for ch in ['A', ' ', '█', '\u{2580}', '\u{24FF}'] {
            assert_eq!(box_glyph(ch), None);
        }
    }

    #[test]
    fn tabla_coherente() {
        assert_eq!(glyph('─'), BoxGlyph::Lines([N, L, N, L]));
        assert_eq!(glyph('│'), BoxGlyph::Lines([L, N, L, N]));
        assert_eq!(glyph('┼'), BoxGlyph::Lines([L, L, L, L]));
        assert_eq!(glyph('┏'), BoxGlyph::Lines([N, H, H, N]));
        assert_eq!(glyph('╬'), BoxGlyph::Lines([D, D, D, D]));
        assert_eq!(glyph('╿'), BoxGlyph::Lines([H, N, L, N]));
        assert_eq!(
            glyph('╭'),
            BoxGlyph::Arc {
                down: true,
                right: true
            }
        );
    }

    #[test]
    fn vertical_contigua_entre_filas() {
        for ch in ['│', '┃', '║', '├', '╠', '┼', '╬'] {
            for row in 0..20 {
                let (above, below) = (cell(4, row), cell(4, row + 1));
                let bottom = rects(ch, above)
                    .iter()
                    .map(|r| r[3])
                    .fold(f32::MIN, f32::max);
                let top = rects(ch, below)
                    .iter()
                    .map(|r| r[1])
                    .fold(f32::MAX, f32::min);
                assert_eq!(bottom, above.bottom, "{ch:?} fila {row}");
                assert_eq!(top, below.top, "{ch:?} fila {row}");
                assert_eq!(above.bottom, below.top);
                // Mismas columnas de trazo en ambas filas.
                let xs = |cell| {
                    let mut xs: Vec<_> = rects(ch, cell)
                        .iter()
                        .filter(|r| r[1] == cell.top)
                        .map(|r| (r[0], r[2]))
                        .collect();
                    xs.sort_by(|a, b| a.0.total_cmp(&b.0));
                    xs
                };
                assert_eq!(xs(above), xs(below), "{ch:?} fila {row}");
            }
        }
    }

    #[test]
    fn horizontal_contigua_entre_columnas() {
        for column in 0..30 {
            let (left, right) = (cell(column, 2), cell(column + 1, 2));
            let end = rects('─', left)
                .iter()
                .map(|r| r[2])
                .fold(f32::MIN, f32::max);
            let start = rects('─', right)
                .iter()
                .map(|r| r[0])
                .fold(f32::MAX, f32::min);
            assert_eq!(end, left.right);
            assert_eq!(start, right.left);
            assert_eq!(left.right, right.left);
        }
    }

    #[test]
    fn linea_recta_es_un_solo_trazo_continuo() {
        let cell = cell(1, 1);
        let mut out = rects('│', cell);
        out.sort_by(|a, b| a[1].total_cmp(&b[1]));
        assert_eq!(out.first().map(|r| r[1]), Some(cell.top));
        assert_eq!(out.last().map(|r| r[3]), Some(cell.bottom));
        // Sin huecos entre brazos y con el mismo ancho.
        for pair in out.windows(2) {
            assert!(pair[1][1] <= pair[0][3]);
            assert_eq!((pair[0][0], pair[0][2]), (pair[1][0], pair[1][2]));
        }
    }

    #[test]
    fn esquina_doble_rodea_la_interior() {
        let cell = cell(0, 0);
        let out = rects('╔', cell);
        assert_eq!(out.len(), 4);
        // La exterior (izquierda) sube más que la interior.
        let verticals: Vec<_> = out.iter().filter(|r| r[3] == cell.bottom).collect();
        assert_eq!(verticals.len(), 2);
        let (outer, inner) = if verticals[0][0] < verticals[1][0] {
            (verticals[0], verticals[1])
        } else {
            (verticals[1], verticals[0])
        };
        assert!(outer[1] < inner[1]);
    }

    #[test]
    fn arco_conecta_con_los_bordes() {
        let cell = cell(2, 3);
        let mut out = Vec::new();
        let arc = arc_shape(true, true, cell, |rect| out.push(rect));
        assert!(arc.sweep);
        assert!(arc.radius > 0.0);
        // El tramo vertical llega al borde inferior y el horizontal al derecho.
        assert!(out.iter().any(|r| r[3] == cell.bottom) || arc.start[1] == cell.bottom);
        assert!(out.iter().any(|r| r[2] == cell.right) || arc.end[0] == cell.right);
        let mirrored = arc_shape(true, false, cell, |_| {});
        assert!(!mirrored.sweep);
    }

    #[test]
    fn discontinua_no_toca_los_bordes() {
        let cell = cell(0, 0);
        let out = rects('┆', cell);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|r| r[1] > cell.top && r[3] < cell.bottom));
    }
}
