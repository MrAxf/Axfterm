//! Fila shapeada encajada en la rejilla.
//!
//! GPUI coloca cada glifo según el *advance* del shaper y la baseline según
//! las métricas de todas las fuentes de la línea. Con glifos de fallback
//! (`✻`, `⎿`…) eso desplaza el resto de la fila en horizontal y cambia su
//! baseline. Aquí cada glifo se pinta en el borde izquierdo de su celda y sobre
//! la baseline fija de la fuente primaria, como hacen alacritty o wezterm.
//!
//! Ligaduras: un glifo que cubre un clúster de N celdas lleva el byte de la
//! primera, así que se ancla a ella y los demás glifos del clúster conservan
//! el *advance* del shaper. Las fuentes con `calt` dan un glifo por celda y
//! encajan sin más. Para aislar una celda (la del cursor) la fila se shapea
//! por segmentos y cada `LineLayout` trae su desplazamiento en bytes.

use super::layout::Metrics;
use axf_ui::gpui::{
    FontId, GlyphId, Hsla, LineLayout, Pixels, Point, StrikethroughStyle, TextRun, UnderlineStyle,
    Window, point,
};

/// Glifos y decoraciones de una fila, posicionados por columna.
#[derive(Debug, Default)]
pub(crate) struct GridRow {
    glyphs: Vec<CellGlyph>,
    decorations: Vec<Decoration>,
    /// Columna shapeada aparte para romper ligaduras (la del cursor).
    split: Option<usize>,
}

/// Un glifo anclado a su celda.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CellGlyph {
    column: usize,
    /// Desplazamiento respecto al primer glifo de la celda (combinantes).
    dx: Pixels,
    font_id: FontId,
    glyph_id: GlyphId,
    is_emoji: bool,
    color: Hsla,
}

/// Subrayado o tachado de un tramo de columnas `[start, end)`.
#[derive(Clone, Debug, PartialEq)]
struct Decoration {
    start: usize,
    end: usize,
    kind: DecorationKind,
}

#[derive(Clone, Debug, PartialEq)]
enum DecorationKind {
    Underline(UnderlineStyle),
    Strikethrough(StrikethroughStyle),
}

impl GridRow {
    /// Construye la fila desde los layouts de GPUI.
    ///
    /// - `layouts`: `(byte de inicio en text, layout)` de cada segmento
    ///   shapeado; sin cortes, uno solo con desplazamiento 0.
    /// - `columns`: `(byte de inicio, columna)` de cada celda en `text`, en
    ///   orden; los combinantes van en los bytes de su celda base.
    /// - `end_column`: columna siguiente a la última celda (cierre de la
    ///   última decoración).
    pub(crate) fn build(
        text: &str,
        layouts: &[(usize, &LineLayout)],
        columns: &[(usize, usize)],
        runs: &[TextRun],
        end_column: usize,
    ) -> Self {
        let column_of = |byte: usize| -> usize {
            let index = columns.partition_point(|(start, _)| *start <= byte);
            index
                .checked_sub(1)
                .and_then(|index| columns.get(index))
                .map_or(0, |(_, column)| *column)
        };

        let mut run_ends = Vec::with_capacity(runs.len());
        let mut offset = 0;
        for run in runs {
            offset += run.len;
            run_ends.push(offset);
        }
        let color_of = |byte: usize| -> Hsla {
            let index = run_ends.partition_point(|end| *end <= byte);
            runs.get(index)
                .or_else(|| runs.last())
                .map_or_else(Hsla::default, |run| run.color)
        };

        let mut glyphs = Vec::new();
        // Primer glifo de la celda actual: (columna, x del shaper).
        let mut anchor: Option<(usize, Pixels)> = None;
        let shaped = layouts.iter().flat_map(|(offset, layout)| {
            layout.runs.iter().flat_map(move |run| {
                run.glyphs
                    .iter()
                    .map(move |glyph| (run.font_id, offset + glyph.index, glyph))
            })
        });
        for (font_id, index, glyph) in shaped {
            let column = column_of(index);
            let x = glyph.position.x;
            let base_x = match anchor {
                Some((anchor_column, anchor_x)) if anchor_column == column => anchor_x,
                _ => {
                    anchor = Some((column, x));
                    x
                }
            };
            // Los espacios no tienen tinta; no hace falta pintarlos.
            if text.as_bytes().get(index) == Some(&b' ') {
                continue;
            }
            glyphs.push(CellGlyph {
                column,
                dx: x - base_x,
                font_id,
                glyph_id: glyph.id,
                is_emoji: glyph.is_emoji,
                color: color_of(index),
            });
        }

        let mut decorations = Vec::new();
        let mut start_byte = 0;
        for run in runs {
            let end_byte = start_byte + run.len;
            let start = column_of(start_byte);
            let end = if end_byte < text.len() {
                column_of(end_byte)
            } else {
                end_column
            };
            if end > start {
                if let Some(style) = run.underline {
                    decorations.push(Decoration {
                        start,
                        end,
                        kind: DecorationKind::Underline(style),
                    });
                }
                if let Some(style) = run.strikethrough {
                    decorations.push(Decoration {
                        start,
                        end,
                        kind: DecorationKind::Strikethrough(style),
                    });
                }
            }
            start_byte = end_byte;
        }

        Self {
            glyphs,
            decorations,
            split: None,
        }
    }

    /// Anota la columna aislada con la que se shapeó la fila.
    pub(crate) fn with_split(mut self, split: Option<usize>) -> Self {
        self.split = split;
        self
    }

    /// Columna aislada al shapear; la caché solo vale si coincide.
    pub(crate) fn split(&self) -> Option<usize> {
        self.split
    }

    /// Pinta la fila con su esquina superior izquierda en `origin`.
    pub(crate) fn paint(&self, origin: Point<Pixels>, metrics: &Metrics, window: &mut Window) {
        let baseline = origin.y + metrics.baseline;
        for glyph in &self.glyphs {
            let position = point(
                origin.x + metrics.cell_width * glyph.column + glyph.dx,
                baseline,
            );
            let result = if glyph.is_emoji {
                window.paint_emoji(position, glyph.font_id, glyph.glyph_id, metrics.font_size)
            } else {
                window.paint_glyph(
                    position,
                    glyph.font_id,
                    glyph.glyph_id,
                    metrics.font_size,
                    glyph.color,
                )
            };
            if let Err(error) = result {
                tracing::trace!(%error, "no se pudo pintar un glifo");
            }
        }

        for decoration in &self.decorations {
            let x = origin.x + metrics.cell_width * decoration.start;
            let width = metrics.cell_width * (decoration.end - decoration.start);
            match &decoration.kind {
                DecorationKind::Underline(style) => {
                    window.paint_underline(point(x, origin.y + metrics.underline_y), width, style);
                }
                DecorationKind::Strikethrough(style) => {
                    window.paint_strikethrough(
                        point(x, origin.y + metrics.strikethrough_y),
                        width,
                        style,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_ui::gpui::{ShapedGlyph, ShapedRun, font, px, rgb};

    fn run(len: usize, color: u32) -> TextRun {
        TextRun {
            len,
            font: font("Test"),
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    fn glyph(index: usize, x: f32) -> ShapedGlyph {
        ShapedGlyph {
            id: GlyphId(index as u32),
            position: point(px(x), px(0.0)),
            index,
            is_emoji: false,
        }
    }

    fn layout(runs: Vec<(usize, Vec<ShapedGlyph>)>) -> LineLayout {
        LineLayout {
            runs: runs
                .into_iter()
                .map(|(font, glyphs)| ShapedRun {
                    font_id: FontId(font),
                    glyphs,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn fallback_glyph_does_not_shift_following_columns() {
        // "✻ ab": `✻` (3 bytes) sale de otra fuente con un advance enorme.
        let text = "✻ ab";
        let layout = layout(vec![
            (1, vec![glyph(0, 0.0)]),
            (0, vec![glyph(3, 13.0), glyph(4, 21.0), glyph(5, 29.0)]),
        ]);
        let columns = [(0, 0), (3, 1), (4, 2), (5, 3)];
        let row = GridRow::build(
            text,
            &[(0, &layout)],
            &columns,
            &[run(text.len(), 0xffffff)],
            4,
        );

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (2, px(0.0)), (3, px(0.0))]);
        assert_eq!(row.glyphs[0].font_id, FontId(1));
    }

    #[test]
    fn combining_marks_keep_offset_within_their_cell() {
        // "éx" como `e` + U+0301 (2 bytes) en la columna 0 y `x` en la 1.
        let text = "e\u{301}x";
        let layout = layout(vec![(0, vec![glyph(0, 0.0), glyph(1, 1.5), glyph(3, 8.0)])]);
        let columns = [(0, 0), (3, 1)];
        let row = GridRow::build(
            text,
            &[(0, &layout)],
            &columns,
            &[run(text.len(), 0xffffff)],
            2,
        );

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (0, px(1.5)), (1, px(0.0))]);
    }

    #[test]
    fn wide_cells_keep_their_column_and_colors_follow_runs() {
        // "漢a": el ancho ocupa las columnas 0–1 y `a` cae en la 2.
        let text = "漢a";
        let layout = layout(vec![(0, vec![glyph(0, 0.0), glyph(3, 16.0)])]);
        let columns = [(0, 0), (3, 2)];
        let runs = [run(3, 0xff0000), run(1, 0x00ff00)];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &runs, 3);

        assert_eq!(row.glyphs[1].column, 2);
        assert_eq!(row.glyphs[0].color, runs[0].color);
        assert_eq!(row.glyphs[1].color, runs[1].color);
    }

    #[test]
    fn decorations_span_run_columns() {
        let text = "ab cd";
        let layout = layout(vec![(0, Vec::new())]);
        let columns = [(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)];
        let mut underlined = run(2, 0xffffff);
        underlined.underline = Some(UnderlineStyle {
            thickness: px(1.0),
            color: None,
            wavy: false,
        });
        let mut struck = run(2, 0xffffff);
        struck.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.0),
            color: None,
        });
        let runs = [underlined, run(1, 0xffffff), struck];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &runs, 5);

        let spans: Vec<_> = row
            .decorations
            .iter()
            .map(|d| {
                (
                    d.start,
                    d.end,
                    matches!(d.kind, DecorationKind::Underline(_)),
                )
            })
            .collect();
        assert_eq!(spans, vec![(0, 2, true), (3, 5, false)]);
    }

    #[test]
    fn spaces_are_not_painted() {
        let text = "a b";
        let layout = layout(vec![(
            0,
            vec![glyph(0, 0.0), glyph(1, 8.0), glyph(2, 16.0)],
        )]);
        let columns = [(0, 0), (1, 1), (2, 2)];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &[run(3, 0xffffff)], 3);
        let columns: Vec<_> = row.glyphs.iter().map(|g| g.column).collect();
        assert_eq!(columns, vec![0, 2]);
    }

    #[test]
    fn ligature_cluster_anchors_to_its_first_cell() {
        // "a=>b": `=>` es un clúster (bytes 1–2) con un solo glifo de 2 celdas.
        let text = "a=>b";
        let layout = layout(vec![(
            0,
            vec![glyph(0, 0.0), glyph(1, 8.0), glyph(3, 24.0)],
        )]);
        let columns = [(0, 0), (1, 1), (2, 2), (3, 3)];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &[run(4, 0xffffff)], 4);

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (1, px(0.0)), (3, px(0.0))]);
    }

    #[test]
    fn multi_glyph_cluster_keeps_shaper_advance() {
        // "===": un clúster de 3 bytes que el shaper entrega en 2 glifos.
        let text = "===";
        let mut second = glyph(0, 12.0);
        second.id = GlyphId(99);
        let layout = layout(vec![(0, vec![glyph(0, 0.0), second])]);
        let columns = [(0, 0), (1, 1), (2, 2)];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &[run(3, 0xffffff)], 3);

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (0, px(12.0))]);
    }

    #[test]
    fn contextual_alternates_stay_one_glyph_per_cell() {
        // `calt` (Fira Code, Cascadia Code): un glifo sustituto por celda.
        let text = "->";
        let layout = layout(vec![(0, vec![glyph(0, 0.0), glyph(1, 8.0)])]);
        let columns = [(0, 0), (1, 1)];
        let row = GridRow::build(text, &[(0, &layout)], &columns, &[run(2, 0xffffff)], 2);

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (1, px(0.0))]);
    }

    #[test]
    fn segments_shift_glyph_indices_by_their_offset() {
        // "a=>": la celda del `>` (byte 2) se shapea aparte, como bajo el cursor.
        let text = "a=>";
        let head = layout(vec![(0, vec![glyph(0, 0.0), glyph(1, 8.0)])]);
        let cursor = layout(vec![(0, vec![glyph(0, 0.0)])]);
        let columns = [(0, 0), (1, 1), (2, 2)];
        let runs = [run(2, 0xff0000), run(1, 0x00ff00)];
        let row = GridRow::build(text, &[(0, &head), (2, &cursor)], &columns, &runs, 3)
            .with_split(Some(2));

        let placed: Vec<_> = row.glyphs.iter().map(|g| (g.column, g.dx)).collect();
        assert_eq!(placed, vec![(0, px(0.0)), (1, px(0.0)), (2, px(0.0))]);
        assert_eq!(row.glyphs[2].color, runs[1].color);
        assert_eq!(row.split(), Some(2));
    }
}
