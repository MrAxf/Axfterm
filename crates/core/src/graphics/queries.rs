//! Respuestas a consultas que alacritty no contesta: `CSI 16 t` (tamaño de
//! celda) y XTSMGRAPHICS (registros de color y geometría Sixel).

use super::splitter::Query;
use super::{CellPixels, MAX_SIDE, sixel};

/// Respuesta para el PTY, o `None` si no aplica.
pub(crate) fn reply(query: Query, cell: CellPixels, enabled: bool) -> Option<Vec<u8>> {
    match query {
        Query::CellSize => Some(format!("\x1b[6;{};{}t", cell.height, cell.width).into_bytes()),
        Query::Graphics { .. } if !enabled => None,
        Query::Graphics { item: 1, .. } => {
            Some(format!("\x1b[?1;0;{}S", sixel::REGISTERS).into_bytes())
        }
        Query::Graphics { item: 2, action } => {
            let (width, height) = if action == 4 {
                (MAX_SIDE, MAX_SIDE)
            } else {
                (
                    (cell.width as usize * cell.cols).min(MAX_SIDE as usize) as u32,
                    (cell.height as usize * cell.rows).min(MAX_SIDE as usize) as u32,
                )
            };
            Some(format!("\x1b[?2;0;{width};{height}S").into_bytes())
        }
        Query::Graphics { item, .. } => Some(format!("\x1b[?{item};1;0S").into_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellPixels = CellPixels {
        width: 9,
        height: 18,
        cols: 80,
        rows: 24,
    };

    #[test]
    fn tamano_de_celda() {
        assert_eq!(
            reply(Query::CellSize, CELL, false),
            Some(b"\x1b[6;18;9t".to_vec())
        );
    }

    #[test]
    fn geometria_sixel_es_la_pantalla() {
        let query = Query::Graphics { item: 2, action: 1 };
        assert_eq!(
            reply(query, CELL, true),
            Some(b"\x1b[?2;0;720;432S".to_vec())
        );
        assert_eq!(reply(query, CELL, false), None);
    }
}
