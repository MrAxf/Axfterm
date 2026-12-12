//! Placeholders Unicode de kitty: la TUI escribe U+10EEEE en las celdas que
//! cubre una colocación virtual (`U=1`).
//!
//! - El color de primer plano lleva el id de la imagen (24 bits en truecolor
//!   o el índice en 256 colores).
//! - Los diacríticos combinantes dan la fila, la columna y el byte alto del
//!   id (índices en [`DIACRITICS`]). Lo que falta se hereda de la celda de la
//!   izquierda: misma fila, columna siguiente y mismo byte alto.
//!
//! <https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders>

use super::VirtualPlacement;
use crate::graphics::ImageSpan;
use crate::graphics::placement::same_tile_row;
use alacritty_terminal::grid::Row;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::vte::ansi::Color;

/// Carácter que kitty reserva para los placeholders.
pub(crate) const PLACEHOLDER: char = '\u{10EEEE}';

/// Diacríticos de fila y columna, ordenados (`rowcolumn-diacritics.txt`).
#[rustfmt::skip]
const DIACRITICS: [char; 297] = [
    '\u{305}', '\u{30D}', '\u{30E}', '\u{310}', '\u{312}', '\u{33D}', '\u{33E}', '\u{33F}',
    '\u{346}', '\u{34A}', '\u{34B}', '\u{34C}', '\u{350}', '\u{351}', '\u{352}', '\u{357}',
    '\u{35B}', '\u{363}', '\u{364}', '\u{365}', '\u{366}', '\u{367}', '\u{368}', '\u{369}',
    '\u{36A}', '\u{36B}', '\u{36C}', '\u{36D}', '\u{36E}', '\u{36F}', '\u{483}', '\u{484}',
    '\u{485}', '\u{486}', '\u{487}', '\u{592}', '\u{593}', '\u{594}', '\u{595}', '\u{597}',
    '\u{598}', '\u{599}', '\u{59C}', '\u{59D}', '\u{59E}', '\u{59F}', '\u{5A0}', '\u{5A1}',
    '\u{5A8}', '\u{5A9}', '\u{5AB}', '\u{5AC}', '\u{5AF}', '\u{5C4}', '\u{610}', '\u{611}',
    '\u{612}', '\u{613}', '\u{614}', '\u{615}', '\u{616}', '\u{617}', '\u{657}', '\u{658}',
    '\u{659}', '\u{65A}', '\u{65B}', '\u{65D}', '\u{65E}', '\u{6D6}', '\u{6D7}', '\u{6D8}',
    '\u{6D9}', '\u{6DA}', '\u{6DB}', '\u{6DC}', '\u{6DF}', '\u{6E0}', '\u{6E1}', '\u{6E2}',
    '\u{6E4}', '\u{6E7}', '\u{6E8}', '\u{6EB}', '\u{6EC}', '\u{730}', '\u{732}', '\u{733}',
    '\u{735}', '\u{736}', '\u{73A}', '\u{73D}', '\u{73F}', '\u{740}', '\u{741}', '\u{743}',
    '\u{745}', '\u{747}', '\u{749}', '\u{74A}', '\u{7EB}', '\u{7EC}', '\u{7ED}', '\u{7EE}',
    '\u{7EF}', '\u{7F0}', '\u{7F1}', '\u{7F3}', '\u{816}', '\u{817}', '\u{818}', '\u{819}',
    '\u{81B}', '\u{81C}', '\u{81D}', '\u{81E}', '\u{81F}', '\u{820}', '\u{821}', '\u{822}',
    '\u{823}', '\u{825}', '\u{826}', '\u{827}', '\u{829}', '\u{82A}', '\u{82B}', '\u{82C}',
    '\u{82D}', '\u{951}', '\u{953}', '\u{954}', '\u{F82}', '\u{F83}', '\u{F86}', '\u{F87}',
    '\u{135D}', '\u{135E}', '\u{135F}', '\u{17DD}', '\u{193A}', '\u{1A17}', '\u{1A75}', '\u{1A76}',
    '\u{1A77}', '\u{1A78}', '\u{1A79}', '\u{1A7A}', '\u{1A7B}', '\u{1A7C}', '\u{1B6B}', '\u{1B6D}',
    '\u{1B6E}', '\u{1B6F}', '\u{1B70}', '\u{1B71}', '\u{1B72}', '\u{1B73}', '\u{1CD0}', '\u{1CD1}',
    '\u{1CD2}', '\u{1CDA}', '\u{1CDB}', '\u{1CE0}', '\u{1DC0}', '\u{1DC1}', '\u{1DC3}', '\u{1DC4}',
    '\u{1DC5}', '\u{1DC6}', '\u{1DC7}', '\u{1DC8}', '\u{1DC9}', '\u{1DCB}', '\u{1DCC}', '\u{1DD1}',
    '\u{1DD2}', '\u{1DD3}', '\u{1DD4}', '\u{1DD5}', '\u{1DD6}', '\u{1DD7}', '\u{1DD8}', '\u{1DD9}',
    '\u{1DDA}', '\u{1DDB}', '\u{1DDC}', '\u{1DDD}', '\u{1DDE}', '\u{1DDF}', '\u{1DE0}', '\u{1DE1}',
    '\u{1DE2}', '\u{1DE3}', '\u{1DE4}', '\u{1DE5}', '\u{1DE6}', '\u{1DFE}', '\u{20D0}', '\u{20D1}',
    '\u{20D4}', '\u{20D5}', '\u{20D6}', '\u{20D7}', '\u{20DB}', '\u{20DC}', '\u{20E1}', '\u{20E7}',
    '\u{20E9}', '\u{20F0}', '\u{2CEF}', '\u{2CF0}', '\u{2CF1}', '\u{2DE0}', '\u{2DE1}', '\u{2DE2}',
    '\u{2DE3}', '\u{2DE4}', '\u{2DE5}', '\u{2DE6}', '\u{2DE7}', '\u{2DE8}', '\u{2DE9}', '\u{2DEA}',
    '\u{2DEB}', '\u{2DEC}', '\u{2DED}', '\u{2DEE}', '\u{2DEF}', '\u{2DF0}', '\u{2DF1}', '\u{2DF2}',
    '\u{2DF3}', '\u{2DF4}', '\u{2DF5}', '\u{2DF6}', '\u{2DF7}', '\u{2DF8}', '\u{2DF9}', '\u{2DFA}',
    '\u{2DFB}', '\u{2DFC}', '\u{2DFD}', '\u{2DFE}', '\u{2DFF}', '\u{A66F}', '\u{A67C}', '\u{A67D}',
    '\u{A6F0}', '\u{A6F1}', '\u{A8E0}', '\u{A8E1}', '\u{A8E2}', '\u{A8E3}', '\u{A8E4}', '\u{A8E5}',
    '\u{A8E6}', '\u{A8E7}', '\u{A8E8}', '\u{A8E9}', '\u{A8EA}', '\u{A8EB}', '\u{A8EC}', '\u{A8ED}',
    '\u{A8EE}', '\u{A8EF}', '\u{A8F0}', '\u{A8F1}', '\u{AAB0}', '\u{AAB2}', '\u{AAB3}', '\u{AAB7}',
    '\u{AAB8}', '\u{AABE}', '\u{AABF}', '\u{AAC1}', '\u{FE20}', '\u{FE21}', '\u{FE22}', '\u{FE23}',
    '\u{FE24}', '\u{FE25}', '\u{FE26}', '\u{10A0F}', '\u{10A38}', '\u{1D185}', '\u{1D186}',
    '\u{1D187}', '\u{1D188}', '\u{1D189}', '\u{1D1AA}', '\u{1D1AB}', '\u{1D1AC}', '\u{1D1AD}',
    '\u{1D242}', '\u{1D243}', '\u{1D244}',
];

/// Valor de un diacrítico de fila o columna.
fn diacritic_value(ch: char) -> Option<u32> {
    DIACRITICS.binary_search(&ch).ok().map(|index| index as u32)
}

/// Parte baja del id de imagen, sacada del color de primer plano.
fn color_id(color: Color) -> Option<u32> {
    match color {
        Color::Spec(rgb) => Some(u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b)),
        Color::Indexed(index) => Some(u32::from(index)),
        Color::Named(_) => None,
    }
}

/// Placeholder decodificado.
#[derive(Clone, Copy)]
struct Decoded {
    column: usize,
    low_id: u32,
    high: u32,
    row: u32,
    col: u32,
}

/// Decodifica la celda `column`, heredando de `previous` lo que falte.
fn decode(cell: &Cell, column: usize, previous: Option<Decoded>) -> Option<Decoded> {
    if cell.c != PLACEHOLDER {
        return None;
    }
    let low_id = color_id(cell.fg)?;
    let mut values = cell
        .zerowidth()
        .into_iter()
        .flatten()
        .filter_map(|&ch| diacritic_value(ch));
    let (row, col, high) = (values.next(), values.next(), values.next());
    let previous = previous.filter(|previous| {
        previous.column + 1 == column
            && previous.low_id == low_id
            && row.is_none_or(|row| row == previous.row)
    });
    let row = row.or(previous.map(|previous| previous.row)).unwrap_or(0);
    let col = col
        .or(previous.map(|previous| previous.col + 1))
        .unwrap_or(0);
    let high = high.or(previous.map(|previous| previous.high)).unwrap_or(0);
    Some(Decoded {
        column,
        low_id,
        high,
        row,
        col,
    })
}

/// Si el carácter es un diacrítico de placeholder.
pub(crate) fn is_diacritic(ch: char) -> bool {
    diacritic_value(ch).is_some()
}

/// Tramos de imagen de los placeholders de una fila. `lookup` da la
/// colocación virtual de un id kitty.
pub(crate) fn row_spans(
    row: &Row<Cell>,
    cols: usize,
    lookup: impl Fn(u32) -> Option<VirtualPlacement>,
) -> Vec<ImageSpan> {
    let mut spans: Vec<ImageSpan> = Vec::new();
    let mut previous = None;
    for column in 0..cols {
        let decoded = decode(&row[Column(column)], column, previous);
        previous = decoded;
        let Some(decoded) = decoded else {
            continue;
        };
        let kitty_id = decoded.high << 24 | decoded.low_id;
        let Some(placement) = lookup(kitty_id) else {
            continue;
        };
        let (tile_row, tile_col) = (decoded.row as usize, decoded.col as usize);
        if tile_row >= placement.rows || tile_col >= placement.cols || tile_col > column {
            continue;
        }
        let span = ImageSpan {
            start: column,
            end: column + 1,
            id: placement.image,
            tile_row,
            col0: column - tile_col,
            width: placement.width,
            height: placement.height,
        };
        match spans.last_mut() {
            Some(last) if last.end == column && same_tile_row(last, &span) => last.end += 1,
            _ => spans.push(span),
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::Rgb;

    const PLACEMENT: VirtualPlacement = VirtualPlacement {
        image: 3,
        cols: 4,
        rows: 2,
        width: 32,
        height: 32,
    };

    fn placeholder(fg: Color, diacritics: &[usize]) -> Cell {
        let mut cell = Cell {
            c: PLACEHOLDER,
            fg,
            ..Cell::default()
        };
        for &index in diacritics {
            cell.push_zerowidth(DIACRITICS[index]);
        }
        cell
    }

    fn rgb(id: u32) -> Color {
        Color::Spec(Rgb {
            r: (id >> 16) as u8,
            g: (id >> 8) as u8,
            b: id as u8,
        })
    }

    fn row(cells: &[Cell]) -> Row<Cell> {
        let mut row = Row::new(8);
        for (column, cell) in cells.iter().enumerate() {
            row[Column(column + 1)] = cell.clone();
        }
        row
    }

    fn lookup(expected: u32) -> impl Fn(u32) -> Option<VirtualPlacement> {
        move |id| (id == expected).then_some(PLACEMENT)
    }

    #[test]
    fn tabla_ordenada() {
        assert!(DIACRITICS.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(diacritic_value('\u{305}'), Some(0));
        assert_eq!(diacritic_value('\u{1D244}'), Some(296));
        assert_eq!(diacritic_value('a'), None);
    }

    #[test]
    fn diacriticos_completos_y_herencia() {
        // Como ratatui-image: diacríticos solo en la primera celda de la fila.
        let cells = [
            placeholder(rgb(7), &[1, 0, 0]),
            placeholder(rgb(7), &[]),
            placeholder(rgb(7), &[]),
            placeholder(rgb(7), &[]),
        ];
        let spans = row_spans(&row(&cells), 8, lookup(7));
        assert_eq!(
            spans,
            vec![ImageSpan {
                start: 1,
                end: 5,
                id: 3,
                tile_row: 1,
                col0: 1,
                width: 32,
                height: 32,
            }]
        );
    }

    #[test]
    fn columna_explicita_desplaza_el_origen() {
        let cells = [placeholder(rgb(7), &[0, 1]), placeholder(rgb(7), &[])];
        let spans = row_spans(&row(&cells), 8, lookup(7));
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end, spans[0].col0), (1, 3, 0));
        // Columna 3 en la celda 1: el origen quedaría fuera de la pantalla.
        let cells = [placeholder(rgb(7), &[0, 3])];
        assert!(row_spans(&row(&cells), 8, lookup(7)).is_empty());
        // Columnas 3 y 4 de un recuadro de 4: la segunda sobra.
        let mut cells = vec![Cell::default(); 3];
        cells.push(placeholder(rgb(7), &[0, 3]));
        cells.push(placeholder(rgb(7), &[]));
        let spans = row_spans(&row(&cells), 8, lookup(7));
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end, spans[0].col0), (4, 5, 1));
    }

    #[test]
    fn id_en_256_colores_y_byte_alto() {
        let cells = [placeholder(Color::Indexed(42), &[0, 0])];
        assert_eq!(row_spans(&row(&cells), 8, lookup(42)).len(), 1);
        let cells = [placeholder(rgb(7), &[0, 0, 5]), placeholder(rgb(7), &[])];
        let spans = row_spans(&row(&cells), 8, lookup(5 << 24 | 7));
        assert_eq!((spans[0].start, spans[0].end), (1, 3));
    }

    #[test]
    fn id_desconocido_o_sin_color() {
        let cells = [placeholder(rgb(9), &[0, 0])];
        assert!(row_spans(&row(&cells), 8, lookup(7)).is_empty());
        let cells = [placeholder(
            Color::Named(alacritty_terminal::vte::ansi::NamedColor::Foreground),
            &[0, 0],
        )];
        assert!(row_spans(&row(&cells), 8, lookup(0)).is_empty());
    }
}
