//! Elementos de bloque (U+2580–U+259F) pintados como quads.
//!
//! Por la fuente, `█ ▀ ▄ ▌ ▐ ▛ …` se rasterizan con antialiasing en x
//! fraccionaria y dos glifos vecinos dejan una línea fina entre ellos (se ve en
//! los logos de opencode y Claude Code). Como quads, cada borde se calcula
//! igual para las dos celdas contiguas y GPUI lo ajusta al píxel del
//! dispositivo, así que se unen sin hueco.

use super::paint::GridPainter;
use super::text::resolve_cell_colors;
use axf_core::SnapshotCell;
use axf_ui::gpui::{Bounds, Hsla, Point, Window, fill, point, size};

/// Rectángulo dentro de la celda, en octavos: `(x0, y0, x1, y1)` en `0..=8`.
type Rect8 = (u8, u8, u8, u8);

/// Cómo se dibuja un elemento de bloque: rectángulos y opacidad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BlockGlyph {
    rects: &'static [Rect8],
    alpha: f32,
}

const FIRST: u32 = 0x2580;

const FULL: Rect8 = (0, 0, 8, 8);
const UL: Rect8 = (0, 0, 4, 4);
const UR: Rect8 = (4, 0, 8, 4);
const LL: Rect8 = (0, 4, 4, 8);
const LR: Rect8 = (4, 4, 8, 8);

const fn solid(rects: &'static [Rect8]) -> BlockGlyph {
    BlockGlyph { rects, alpha: 1.0 }
}

const fn shade(alpha: f32) -> BlockGlyph {
    BlockGlyph {
        rects: &[FULL],
        alpha,
    }
}

/// Tabla indexada por `ch - U+2580`.
const TABLE: [BlockGlyph; 32] = [
    solid(&[(0, 0, 8, 4)]), // ▀ mitad superior
    solid(&[(0, 7, 8, 8)]), // ▁ octavo inferior
    solid(&[(0, 6, 8, 8)]), // ▂ cuarto inferior
    solid(&[(0, 5, 8, 8)]), // ▃ tres octavos inferiores
    solid(&[(0, 4, 8, 8)]), // ▄ mitad inferior
    solid(&[(0, 3, 8, 8)]), // ▅ cinco octavos inferiores
    solid(&[(0, 2, 8, 8)]), // ▆ tres cuartos inferiores
    solid(&[(0, 1, 8, 8)]), // ▇ siete octavos inferiores
    solid(&[FULL]),         // █ bloque completo
    solid(&[(0, 0, 7, 8)]), // ▉ siete octavos izquierdos
    solid(&[(0, 0, 6, 8)]), // ▊ tres cuartos izquierdos
    solid(&[(0, 0, 5, 8)]), // ▋ cinco octavos izquierdos
    solid(&[(0, 0, 4, 8)]), // ▌ mitad izquierda
    solid(&[(0, 0, 3, 8)]), // ▍ tres octavos izquierdos
    solid(&[(0, 0, 2, 8)]), // ▎ cuarto izquierdo
    solid(&[(0, 0, 1, 8)]), // ▏ octavo izquierdo
    solid(&[(4, 0, 8, 8)]), // ▐ mitad derecha
    shade(0.25),            // ░ sombra clara
    shade(0.5),             // ▒ sombra media
    shade(0.75),            // ▓ sombra oscura
    solid(&[(0, 0, 8, 1)]), // ▔ octavo superior
    solid(&[(7, 0, 8, 8)]), // ▕ octavo derecho
    solid(&[LL]),           // ▖
    solid(&[LR]),           // ▗
    solid(&[UL]),           // ▘
    solid(&[UL, LL, LR]),   // ▙
    solid(&[UL, LR]),       // ▚
    solid(&[UL, UR, LL]),   // ▛
    solid(&[UL, UR, LR]),   // ▜
    solid(&[UR]),           // ▝
    solid(&[UR, LL]),       // ▞
    solid(&[UR, LL, LR]),   // ▟
];

/// Geometría de `ch` si es un elemento de bloque; `None` para el resto.
pub(super) fn block_glyph(ch: char) -> Option<BlockGlyph> {
    let index = (ch as u32).checked_sub(FIRST)?;
    TABLE.get(index as usize).copied()
}

impl GridPainter<'_> {
    /// Elementos de bloque de una fila en su color de primer plano.
    pub(super) fn block_glyphs_row(&self, cells: &[SnapshotCell], row: usize, window: &mut Window) {
        for (column, cell) in cells.iter().enumerate().take(self.cols) {
            if cell.attrs.hidden || cell.attrs.wide_spacer {
                continue;
            }
            if let Some(glyph) = block_glyph(cell.ch) {
                let (foreground, _) = resolve_cell_colors(cell, &self.metrics.palette);
                self.block(glyph, column, row, foreground, window);
            }
        }
    }

    /// Pinta `glyph` en la celda `(column, row)`.
    ///
    /// Los bordes se calculan como `origen + tamaño * (celda + fracción)`, igual
    /// para las dos celdas contiguas, así que comparten el mismo valor.
    pub(super) fn block(
        &self,
        glyph: BlockGlyph,
        column: usize,
        row: usize,
        color: Hsla,
        window: &mut Window,
    ) {
        let Point { x, y } = self.origin;
        let (cell_width, line_height) = (self.metrics.cell_width, self.metrics.line_height);
        let edge_x = |eighths: u8| x + cell_width * (column as f32 + f32::from(eighths) / 8.0);
        let edge_y = |eighths: u8| y + line_height * (row as f32 + f32::from(eighths) / 8.0);
        let color = color.opacity(color.a * glyph.alpha);
        for &(x0, y0, x1, y1) in glyph.rects {
            let (left, top) = (edge_x(x0), edge_y(y0));
            let bounds = Bounds::new(point(left, top), size(edge_x(x1) - left, edge_y(y1) - top));
            window.paint_quad(fill(bounds, color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mapa de 8×8 octavos cubiertos por el glifo.
    fn coverage(glyph: BlockGlyph) -> [[bool; 8]; 8] {
        let mut map = [[false; 8]; 8];
        for &(x0, y0, x1, y1) in glyph.rects {
            for row in map.iter_mut().take(y1 as usize).skip(y0 as usize) {
                for cell in row.iter_mut().take(x1 as usize).skip(x0 as usize) {
                    *cell = true;
                }
            }
        }
        map
    }

    fn glyph(ch: char) -> BlockGlyph {
        block_glyph(ch).unwrap_or_else(|| panic!("{ch:?} debería ser un bloque"))
    }

    #[test]
    fn cubre_todo_el_rango_y_nada_fuera() {
        for code in 0x2580..=0x259F {
            let ch = char::from_u32(code).unwrap_or(' ');
            let glyph = glyph(ch);
            assert!(!glyph.rects.is_empty());
            for &(x0, y0, x1, y1) in glyph.rects {
                assert!(x0 < x1 && x1 <= 8 && y0 < y1 && y1 <= 8, "{ch:?}");
            }
        }
        for ch in ['A', ' ', '─', '\u{257F}', '\u{25A0}'] {
            assert_eq!(block_glyph(ch), None);
        }
    }

    #[test]
    fn bloque_completo_cubre_la_celda() {
        assert_eq!(coverage(glyph('█')), [[true; 8]; 8]);
        assert_eq!(glyph('█').alpha, 1.0);
    }

    #[test]
    fn mitades_se_complementan() {
        let union = |a: char, b: char| {
            let (a, b) = (coverage(glyph(a)), coverage(glyph(b)));
            let mut map = [[false; 8]; 8];
            for y in 0..8 {
                for x in 0..8 {
                    assert!(!(a[y][x] && b[y][x]), "solapan en ({x}, {y})");
                    map[y][x] = a[y][x] || b[y][x];
                }
            }
            map
        };
        assert_eq!(union('▀', '▄'), [[true; 8]; 8]);
        assert_eq!(union('▌', '▐'), [[true; 8]; 8]);
    }

    #[test]
    fn cuadrantes_compuestos_son_la_union_de_los_simples() {
        let quadrants = |ch: char| {
            let map = coverage(glyph(ch));
            [map[0][0], map[0][7], map[7][0], map[7][7]]
        };
        assert_eq!(quadrants('▘'), [true, false, false, false]);
        assert_eq!(quadrants('▝'), [false, true, false, false]);
        assert_eq!(quadrants('▖'), [false, false, true, false]);
        assert_eq!(quadrants('▗'), [false, false, false, true]);
        assert_eq!(quadrants('▙'), [true, false, true, true]);
        assert_eq!(quadrants('▚'), [true, false, false, true]);
        assert_eq!(quadrants('▛'), [true, true, true, false]);
        assert_eq!(quadrants('▜'), [true, true, false, true]);
        assert_eq!(quadrants('▞'), [false, true, true, false]);
        assert_eq!(quadrants('▟'), [false, true, true, true]);
    }

    #[test]
    fn sombras_son_celda_completa_translucida() {
        assert_eq!(glyph('░').alpha, 0.25);
        assert_eq!(glyph('▒').alpha, 0.5);
        assert_eq!(glyph('▓').alpha, 0.75);
        assert_eq!(coverage(glyph('▓')), [[true; 8]; 8]);
    }
}
