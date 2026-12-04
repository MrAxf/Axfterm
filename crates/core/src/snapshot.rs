//! Instantáneas del buffer de una terminal.
//!
//! El historial se guarda como una transcripción ANSI del grid (historial +
//! pantalla) para poder restaurarlo con el mismo parser que interpreta el PTY.
//! El formato es autónomo, versionado y con checksum; si algo no cuadra, la
//! app descarta la instantánea y abre una terminal nueva desde cero.
//!
//! No se guardan hipervínculos, selección, modos de ratón ni la pantalla
//! alternativa: solo el contenido visible que el usuario puede volver a leer.

use std::fmt::Write as _;

use alacritty_terminal::grid::{Dimensions, Grid, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use crate::engine::{Attrs, CellColor, SnapshotCell};

/// Versión del formato de instantánea que entiende esta build.
pub const SNAPSHOT_VERSION: u32 = 1;

/// Tope de bytes de la transcripción por terminal (ADR 0005/0008).
pub const MAX_SNAPSHOT_BYTES: usize = 2 * 1024 * 1024;

const MAGIC: &str = "AXFSNAP";
const MAX_COLS: u16 = 2000;
const MAX_ROWS: u16 = 512;

/// Error al leer una instantánea.
#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    /// El archivo no empieza con la firma esperada.
    #[error("no es una instantánea de Axfterm")]
    Magic,
    /// Versión futura o desconocida.
    #[error("instantánea con versión no soportada: {0}")]
    UnsupportedVersion(u32),
    /// Cabecera truncada o con campos inválidos.
    #[error("cabecera de instantánea inválida")]
    Header,
    /// El cuerpo supera el límite o no coincide con la longitud declarada.
    #[error("instantánea demasiado grande o truncada")]
    TooLarge,
    /// El checksum no coincide con el cuerpo.
    #[error("checksum de instantánea incorrecto")]
    Checksum,
    /// Dimensiones fuera del rango que puede tener una ventana.
    #[error("dimensiones de instantánea fuera de rango: {cols}x{rows}")]
    Dimensions {
        /// Columnas declaradas.
        cols: u32,
        /// Filas declaradas.
        rows: u32,
    },
}

/// Buffer exportado por una terminal.
///
/// `cursor_line` solo existe en memoria (no se serializa): es la fila de la
/// transcripción donde estaba el cursor al capturar, para que la app pueda
/// recuperar el texto que el usuario dejó sin enviar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalSnapshot {
    cols: u16,
    rows: u16,
    truncated: bool,
    body: Vec<u8>,
    cursor_line: Option<usize>,
    screen_lines: Vec<String>,
}

/// Fin de fila en el cuerpo: el cuerpo solo contiene SGR y texto imprimible
/// (los controles se sustituyen por espacios), así que `\r\n` siempre separa
/// filas.
const ROW_END: &[u8] = b"\r\n";
/// Reset final que precede al prompt del shell nuevo.
const RESET: &[u8] = b"\x1b[0m";

impl TerminalSnapshot {
    /// Columnas del grid original.
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Filas visibles del grid original.
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// `true` si el tope de bytes obligó a descartar las líneas más antiguas.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// `true` si no hay contenido que restaurar.
    pub fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    /// Cuerpo ANSI que se entrega al parser al restaurar.
    pub(crate) fn body(&self) -> &[u8] {
        &self.body
    }

    /// Fila (índice en [`Self::lines_text`]) donde estaba el cursor, si cayó
    /// en una fila con contenido. No sobrevive a `encode`/`decode`.
    pub fn cursor_line(&self) -> Option<usize> {
        self.cursor_line
    }

    /// Texto plano de cada fila, sin secuencias SGR ni espacios finales.
    pub fn lines_text(&self) -> Vec<String> {
        self.row_ranges()
            .into_iter()
            .map(|(start, end)| strip_sgr(&self.body[start..end], false))
            .collect()
    }

    /// Texto de una fila sin las celdas atenuadas (SGR 2): los placeholders y
    /// las predicciones de shells y TUIs se pintan así y no son del usuario.
    pub fn typed_text(&self, index: usize) -> Option<String> {
        let (start, end) = *self.row_ranges().get(index)?;
        Some(strip_sgr(&self.body[start..end], true))
    }

    /// Filas visibles de la pantalla activa al capturar (también la
    /// alternativa, si una TUI la usaba), sin celdas atenuadas. Solo en
    /// memoria: sirve para recuperar lo que el usuario escribía en un agente.
    pub fn screen_lines(&self) -> &[String] {
        &self.screen_lines
    }

    /// Adjunta las filas visibles de la pantalla activa.
    pub(crate) fn with_screen_lines(mut self, lines: Vec<String>) -> Self {
        self.screen_lines = lines;
        self
    }

    /// Descarta la fila `index` y todas las de debajo. Si no queda contenido,
    /// la instantánea queda vacía.
    pub fn truncate_at_line(&mut self, index: usize) {
        let ranges = self.row_ranges();
        let Some(&(start, _)) = ranges.get(index) else {
            return;
        };
        self.body.truncate(start);
        if self.cursor_line.is_some_and(|line| line >= index) {
            self.cursor_line = None;
        }
        // Las filas en blanco que quedan al final no aportan.
        while self.body.ends_with(ROW_END) {
            let without = self.body.len() - ROW_END.len();
            let previous_end = self.body[..without]
                .windows(ROW_END.len())
                .rposition(|window| window == ROW_END)
                .map_or(0, |position| position + ROW_END.len());
            if !strip_sgr(&self.body[previous_end..without], false).is_empty() {
                break;
            }
            self.body.truncate(previous_end);
        }
        if !self.body.is_empty() {
            self.body.extend_from_slice(RESET);
        }
    }

    /// Rangos `[inicio, fin)` del contenido de cada fila (sin el `\r\n`).
    fn row_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let mut start = 0;
        let mut index = 0;
        while index + ROW_END.len() <= self.body.len() {
            if &self.body[index..index + ROW_END.len()] == ROW_END {
                ranges.push((start, index));
                index += ROW_END.len();
                start = index;
            } else {
                index += 1;
            }
        }
        ranges
    }

    /// Serializa cabecera + cuerpo.
    pub fn encode(&self) -> Vec<u8> {
        let header = format!(
            "{MAGIC} {SNAPSHOT_VERSION} {} {} {} {} {:016x}\n",
            self.cols,
            self.rows,
            u8::from(self.truncated),
            self.body.len(),
            checksum(&self.body),
        );
        let mut bytes = Vec::with_capacity(header.len() + self.body.len());
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&self.body);
        bytes
    }

    /// Lee y valida una instantánea.
    pub fn decode(bytes: &[u8]) -> Result<Self, SnapshotError> {
        let newline = bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or(SnapshotError::Header)?;
        let header = std::str::from_utf8(&bytes[..newline]).map_err(|_| SnapshotError::Header)?;
        let mut fields = header.split(' ');
        if fields.next() != Some(MAGIC) {
            return Err(SnapshotError::Magic);
        }
        let version: u32 = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or(SnapshotError::Header)?;
        if version != SNAPSHOT_VERSION {
            return Err(SnapshotError::UnsupportedVersion(version));
        }
        let cols: u16 = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or(SnapshotError::Header)?;
        let rows: u16 = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or(SnapshotError::Header)?;
        let truncated: u8 = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or(SnapshotError::Header)?;
        let declared: usize = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or(SnapshotError::Header)?;
        let expected: u64 = fields
            .next()
            .and_then(|value| u64::from_str_radix(value, 16).ok())
            .ok_or(SnapshotError::Header)?;
        if fields.next().is_some() {
            return Err(SnapshotError::Header);
        }
        if cols == 0 || rows == 0 || cols > MAX_COLS || rows > MAX_ROWS {
            return Err(SnapshotError::Dimensions {
                cols: u32::from(cols),
                rows: u32::from(rows),
            });
        }
        if declared > MAX_SNAPSHOT_BYTES {
            return Err(SnapshotError::TooLarge);
        }
        let body_start = newline + 1;
        let body = &bytes[body_start..];
        if body.len() != declared {
            return Err(SnapshotError::TooLarge);
        }
        if checksum(body) != expected {
            return Err(SnapshotError::Checksum);
        }
        Ok(Self {
            cols,
            rows,
            truncated: truncated != 0,
            body: body.to_vec(),
            cursor_line: None,
            screen_lines: Vec::new(),
        })
    }
}

/// Exporta historial y pantalla de un grid.
///
/// Se conservan las líneas más recientes si la transcripción supera `limit`.
pub(crate) fn capture(grid: &Grid<Cell>, limit: usize) -> TerminalSnapshot {
    let cols = grid.columns();
    let rows = grid.screen_lines();
    let (Ok(cols), Ok(rows)) = (u16::try_from(cols), u16::try_from(rows)) else {
        return empty();
    };
    if cols == 0 || rows == 0 || cols > MAX_COLS || rows > MAX_ROWS {
        return empty();
    }

    let mut encoded = Vec::new();
    let mut bytes = 0usize;
    let mut truncated = false;
    let mut seen_content = false;
    let top = grid.topmost_line().0;
    let bottom = grid.bottommost_line().0;
    let cursor = grid.cursor.point.line.0;
    // Posición del cursor contada desde la fila más reciente capturada.
    let mut cursor_from_end = None;

    // De abajo arriba: primero interesan las líneas más recientes.
    for line in (top..=bottom).rev() {
        let row = &grid[Line(line)];
        let has_content = (0..usize::from(cols))
            .rev()
            .any(|column| !is_blank(&row[Column(column)]));
        if !seen_content && !has_content {
            // Líneas en blanco al final de la pantalla: no aportan.
            continue;
        }
        seen_content = true;
        let buffer = encode_row(row, usize::from(cols));
        // Reserva para el reset final que devuelve los atributos por defecto
        // antes del prompt del shell nuevo.
        if bytes.saturating_add(buffer.len()).saturating_add(4) > limit {
            truncated = true;
            break;
        }
        bytes += buffer.len();
        if line == cursor && has_content {
            cursor_from_end = Some(encoded.len());
        }
        encoded.push(buffer);
    }

    // Tampoco interesan las líneas en blanco más antiguas del historial.
    while encoded.last().is_some_and(|row| row == b"\r\n") {
        encoded.pop();
    }
    let cursor_line = cursor_from_end
        .filter(|from_end| *from_end < encoded.len())
        .map(|from_end| encoded.len() - 1 - from_end);
    encoded.reverse();

    let mut body = Vec::with_capacity(bytes + 4);
    for row in encoded {
        body.extend_from_slice(&row);
    }
    if !body.is_empty() {
        // El prompt del shell nuevo debe empezar con los atributos por defecto.
        body.extend_from_slice(RESET);
    }

    TerminalSnapshot {
        cols,
        rows,
        truncated,
        body,
        cursor_line,
        screen_lines: Vec::new(),
    }
}

fn empty() -> TerminalSnapshot {
    TerminalSnapshot {
        cols: 0,
        rows: 0,
        truncated: false,
        body: Vec::new(),
        cursor_line: None,
        screen_lines: Vec::new(),
    }
}

/// Quita las secuencias CSI (solo hay SGR) y los espacios finales. Con
/// `skip_dim`, los caracteres atenuados (SGR 2) se sustituyen por espacios.
fn strip_sgr(bytes: &[u8], skip_dim: bool) -> String {
    let mut text = Vec::with_capacity(bytes.len());
    let mut index = 0;
    let mut dim = false;
    while index < bytes.len() {
        if bytes[index] == 0x1b && bytes.get(index + 1) == Some(&b'[') {
            index += 2;
            let params_start = index;
            while index < bytes.len() && !(0x40..=0x7e).contains(&bytes[index]) {
                index += 1;
            }
            if bytes.get(index) == Some(&b'm') {
                dim = sgr_sets_dim(&bytes[params_start..index], dim);
            }
            index += 1;
            continue;
        }
        // Inicio de un carácter UTF-8 completo.
        let width = utf8_width(bytes[index]);
        let end = (index + width).min(bytes.len());
        if skip_dim && dim {
            text.push(b' ');
        } else {
            text.extend_from_slice(&bytes[index..end]);
        }
        index = end;
    }
    String::from_utf8_lossy(&text).trim_end().to_owned()
}

/// Estado de atenuación tras aplicar los parámetros de un SGR. Los colores
/// extendidos (`38;5;n`, `38;2;r;g;b`) se saltan para no confundir su `2`.
fn sgr_sets_dim(params: &[u8], mut dim: bool) -> bool {
    let text = String::from_utf8_lossy(params);
    let mut parts = text.split(';');
    if text.is_empty() {
        return false;
    }
    while let Some(part) = parts.next() {
        match part {
            "" | "0" => dim = false,
            "2" => dim = true,
            "22" => dim = false,
            "38" | "48" | "58" => match parts.next() {
                Some("5") => {
                    parts.next();
                }
                Some("2") => {
                    parts.next();
                    parts.next();
                    parts.next();
                }
                _ => {}
            },
            _ => {}
        }
    }
    dim
}

fn utf8_width(first: u8) -> usize {
    match first {
        0xf0..=0xff => 4,
        0xe0..=0xef => 3,
        0xc0..=0xdf => 2,
        _ => 1,
    }
}

/// Texto de las filas visibles del grid, sin celdas atenuadas ni espacios
/// finales.
pub(crate) fn screen_text(grid: &Grid<Cell>) -> Vec<String> {
    let cols = grid.columns();
    (0..grid.screen_lines())
        .map(|line| {
            let row = &grid[Line(line as i32)];
            let mut text = String::with_capacity(cols);
            for column in 0..cols {
                let cell = &row[Column(column)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                if cell.flags.contains(Flags::DIM) || cell.c.is_control() {
                    text.push(' ');
                    continue;
                }
                text.push(cell.c);
                if let Some(zerowidth) = cell.zerowidth() {
                    text.extend(zerowidth.iter());
                }
            }
            text.trim_end().to_owned()
        })
        .collect()
}

fn encode_row(row: &Row<Cell>, cols: usize) -> Vec<u8> {
    let last = (0..cols)
        .rev()
        .find(|column| !is_blank(&row[Column(*column)]));
    let Some(last) = last else {
        return b"\r\n".to_vec();
    };

    let mut out = b"\x1b[0m".to_vec();
    let mut style = Style::default();
    for column in 0..=last {
        let cell = &row[Column(column)];
        // El espaciador normal pertenece al carácter ancho anterior. El
        // espaciador inicial sí se conserva como espacio para no desplazar la
        // fila cuando un carácter ancho no cupo al final de la anterior.
        if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let next = Style::from_cell(cell);
        if next != style {
            next.write_sgr(&mut out);
            style = next;
        }
        let character = if cell.c.is_control() { ' ' } else { cell.c };
        push_char(&mut out, character);
        if let Some(zerowidth) = cell.zerowidth() {
            for character in zerowidth {
                push_char(&mut out, *character);
            }
        }
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn push_char(out: &mut Vec<u8>, character: char) {
    let mut buffer = [0u8; 4];
    out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
}

fn is_blank(cell: &Cell) -> bool {
    let text = cell.c == ' ' || cell.c == '\0';
    let default_colors = matches!(cell.fg, Color::Named(NamedColor::Foreground))
        && matches!(cell.bg, Color::Named(NamedColor::Background));
    let visible = Flags::BOLD
        | Flags::DIM
        | Flags::ITALIC
        | Flags::UNDERLINE
        | Flags::INVERSE
        | Flags::STRIKEOUT
        | Flags::HIDDEN
        | Flags::WIDE_CHAR;
    let unadorned = !cell.flags.intersects(visible);
    let no_combining = cell.zerowidth().is_none_or(<[char]>::is_empty);
    text && default_colors && unadorned && no_combining
}

/// Atributos que importan al SGR; ancho y espaciador son geometría.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Style {
    fg: CellColor,
    bg: CellColor,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    reverse: bool,
    strikethrough: bool,
    hidden: bool,
}

impl Style {
    fn from_cell(cell: &Cell) -> Self {
        let attrs = attrs_of(cell);
        Self {
            fg: color_of(cell.fg),
            bg: color_of(cell.bg),
            bold: attrs.bold,
            dim: attrs.dim,
            italic: attrs.italic,
            underline: attrs.underline,
            reverse: attrs.reverse,
            strikethrough: attrs.strikethrough,
            hidden: attrs.hidden,
        }
    }

    fn write_sgr(self, out: &mut Vec<u8>) {
        let mut sequence = String::from("\x1b[0");
        if self.bold {
            sequence.push_str(";1");
        }
        if self.dim {
            sequence.push_str(";2");
        }
        if self.italic {
            sequence.push_str(";3");
        }
        if self.underline {
            sequence.push_str(";4");
        }
        if self.reverse {
            sequence.push_str(";7");
        }
        if self.hidden {
            sequence.push_str(";8");
        }
        if self.strikethrough {
            sequence.push_str(";9");
        }
        match self.fg {
            CellColor::Default => {}
            CellColor::Indexed(index) => {
                let _ = write!(sequence, ";38;5;{index}");
            }
            CellColor::Rgb(rgb) => {
                let _ = write!(
                    sequence,
                    ";38;2;{};{};{}",
                    (rgb >> 16) & 0xff,
                    (rgb >> 8) & 0xff,
                    rgb & 0xff
                );
            }
        }
        match self.bg {
            CellColor::Default => {}
            CellColor::Indexed(index) => {
                let _ = write!(sequence, ";48;5;{index}");
            }
            CellColor::Rgb(rgb) => {
                let _ = write!(
                    sequence,
                    ";48;2;{};{};{}",
                    (rgb >> 16) & 0xff,
                    (rgb >> 8) & 0xff,
                    rgb & 0xff
                );
            }
        }
        sequence.push('m');
        out.extend_from_slice(sequence.as_bytes());
    }
}

pub(crate) fn snapshot_cell(cell: &Cell) -> SnapshotCell {
    SnapshotCell {
        ch: cell.c,
        fg: color_of(cell.fg),
        bg: color_of(cell.bg),
        attrs: attrs_of(cell),
    }
}

pub(crate) fn attrs_of(cell: &Cell) -> Attrs {
    Attrs {
        bold: cell.flags.contains(Flags::BOLD),
        dim: cell.flags.contains(Flags::DIM),
        italic: cell.flags.contains(Flags::ITALIC),
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        reverse: cell.flags.contains(Flags::INVERSE),
        strikethrough: cell.flags.contains(Flags::STRIKEOUT),
        hidden: cell.flags.contains(Flags::HIDDEN),
        wide_spacer: cell.flags.contains(Flags::WIDE_CHAR_SPACER),
        wide: cell.flags.contains(Flags::WIDE_CHAR),
    }
}

pub(crate) fn color_of(color: Color) -> CellColor {
    match color {
        Color::Named(named) => match named as usize {
            0..=15 => CellColor::Indexed(named as u8),
            256 | 267 | 268 => CellColor::Default,
            257 => CellColor::Default,
            258 => CellColor::Indexed(8),
            259..=266 => CellColor::Indexed((named as usize - 259) as u8),
            _ => CellColor::Default,
        },
        Color::Indexed(index) => CellColor::Indexed(index),
        Color::Spec(rgb) => {
            CellColor::Rgb(u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b))
        }
    }
}

/// FNV-1a de 64 bits sobre el cuerpo ANSI.
fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
