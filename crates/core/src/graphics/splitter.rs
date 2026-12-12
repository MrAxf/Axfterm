//! Separa del flujo del PTY las secuencias de imagen antes de vte.
//!
//! vte 0.15 descarta APC y alacritty solo registra DCS, así que Sixel
//! (`ESC P <params> q <datos> ESC \`) y kitty graphics (`ESC _ G <datos> ESC \`)
//! se recortan aquí y nunca llegan al parser. El resto de bytes pasa intacto,
//! en el mismo orden, como segmentos de texto.
//!
//! El estado se conserva entre bloques: una secuencia puede llegar partida en
//! varias lecturas del PTY. Un `ESC` al final de un bloque se retiene hasta
//! saber si abre una secuencia de imagen; si no, se entrega como texto antes
//! que el bloque siguiente, y vte lo ve igual que si no se hubiera cortado.
//!
//! También detecta, sin consumirlas, las consultas CSI que alacritty no
//! responde (`CSI 16 t`, XTSMGRAPHICS): siguen llegando a vte, que las ignora.

/// Tope de bytes de una secuencia de imagen. Al superarlo se descarta entera.
pub(crate) const SEQUENCE_LIMIT: usize = 64 * 1024 * 1024;

/// Tope de los parámetros de un DCS o CSI vigilado.
const PARAMS_LIMIT: usize = 64;

const ESC: u8 = 0x1b;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

/// Trozo del flujo ya clasificado.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Segment<'a> {
    /// Bytes para vte, tal cual.
    Text(&'a [u8]),
    /// Datos Sixel tras `q`, sin el ST. Los parámetros del DCS se descartan.
    Sixel(Vec<u8>),
    /// Comando de kitty graphics: lo que va tras `ESC _ G`, sin el ST.
    Kitty(Vec<u8>),
    /// Consulta CSI que responde Axfterm.
    Query(Query),
}

/// Consultas CSI que alacritty no responde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Query {
    /// `CSI 16 t`: tamaño de celda en píxeles.
    CellSize,
    /// XTSMGRAPHICS (`CSI ? Pi ; Pa ; Pv S`) de lectura.
    Graphics {
        /// 1 = registros de color, 2 = geometría Sixel.
        item: u16,
        /// 1 = leer, 4 = leer el máximo.
        action: u16,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    /// Tras `ESC`.
    Esc,
    /// Tras `ESC P`: parámetros e intermedios hasta el final.
    DcsEntry,
    /// Tras `ESC _`: falta ver si es `G`.
    ApcEntry,
    /// Dentro de una secuencia de imagen.
    Body,
    /// `ESC` dentro de una secuencia de imagen.
    BodyEsc,
    /// Tras `ESC [`: parámetros de una CSI (se vigilan, no se consumen).
    Csi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BodyKind {
    #[default]
    Sixel,
    Kitty,
}

/// Separador incremental de secuencias de imagen.
#[derive(Debug, Default)]
pub(crate) struct Splitter {
    state: State,
    /// Bytes retenidos que aún no se han entregado: el `ESC` y la cabecera de
    /// una secuencia que puede ser de imagen.
    held: Vec<u8>,
    /// Parámetros de la CSI vigilada.
    csi: Vec<u8>,
    kind: BodyKind,
    body: Vec<u8>,
    overflow: bool,
}

impl Splitter {
    /// Procesa un bloque y entrega los segmentos en orden a `sink`.
    pub(crate) fn advance(&mut self, bytes: &[u8], sink: &mut impl FnMut(Segment<'_>)) {
        // Camino rápido: sin ESC y sin secuencia abierta, todo es texto.
        if self.state == State::Ground && !bytes.contains(&ESC) {
            if !bytes.is_empty() {
                sink(Segment::Text(bytes));
            }
            return;
        }

        // Inicio del texto pendiente de entregar dentro de `bytes`.
        let mut text_start = 0;
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            match self.state {
                State::Ground => {
                    if byte == ESC {
                        self.state = State::Esc;
                        // El ESC queda en el texto salvo que abra una imagen;
                        // si es el último byte del bloque se retiene abajo.
                    }
                }
                State::Esc => match byte {
                    b'P' | b'_' => {
                        // El ESC puede estar en este bloque o retenido del
                        // anterior; en ambos casos sale del texto.
                        let esc_in_chunk = self.held.is_empty();
                        let text_end = if esc_in_chunk {
                            index.saturating_sub(1)
                        } else {
                            index
                        };
                        if text_end > text_start {
                            sink(Segment::Text(&bytes[text_start..text_end]));
                        }
                        self.held.clear();
                        self.held.extend_from_slice(&[ESC, byte]);
                        self.state = if byte == b'P' {
                            State::DcsEntry
                        } else {
                            State::ApcEntry
                        };
                        text_start = index + 1;
                    }
                    b'[' => {
                        self.flush_held(sink);
                        self.csi.clear();
                        self.state = State::Csi;
                    }
                    ESC => self.flush_held(sink),
                    _ => {
                        self.flush_held(sink);
                        self.state = State::Ground;
                    }
                },
                State::Csi => match byte {
                    0x20..=0x3f => {
                        if self.csi.len() < PARAMS_LIMIT {
                            self.csi.push(byte);
                        }
                    }
                    0x40..=0x7e => {
                        self.state = State::Ground;
                        if let Some(query) = parse_query(&self.csi, byte) {
                            // La consulta también llega a vte; se responde
                            // después del texto que la contiene.
                            sink(Segment::Text(&bytes[text_start..=index]));
                            text_start = index + 1;
                            sink(Segment::Query(query));
                        }
                    }
                    ESC => self.state = State::Esc,
                    _ => self.state = State::Ground,
                },
                State::DcsEntry => match byte {
                    0x20..=0x3f if self.held.len() < PARAMS_LIMIT => self.held.push(byte),
                    b'q' if self.held[2..]
                        .iter()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b';')) =>
                    {
                        self.open_body(BodyKind::Sixel);
                        text_start = index + 1;
                    }
                    _ => {
                        // Otro DCS (DECRQSS, tmux...): se devuelve a vte entero.
                        self.flush_held(sink);
                        self.state = State::Ground;
                        text_start = index;
                        continue;
                    }
                },
                State::ApcEntry => {
                    if byte == b'G' {
                        self.open_body(BodyKind::Kitty);
                        text_start = index + 1;
                    } else {
                        self.flush_held(sink);
                        self.state = State::Ground;
                        text_start = index;
                        continue;
                    }
                }
                State::Body => match byte {
                    ESC => self.state = State::BodyEsc,
                    CAN | SUB => {
                        self.discard_body();
                        self.state = State::Ground;
                        text_start = index + 1;
                    }
                    _ => {
                        self.push_body(byte);
                    }
                },
                State::BodyEsc => {
                    if byte == b'\\' {
                        self.finish_body(sink);
                        self.state = State::Ground;
                        text_start = index + 1;
                    } else {
                        // Un ESC que no forma ST cancela la imagen y abre otra
                        // secuencia: se reprocesa desde `Esc`. El ESC ya no
                        // está en este bloque (o está, pero fuera del texto).
                        self.discard_body();
                        self.held.clear();
                        self.held.push(ESC);
                        self.state = State::Esc;
                        text_start = index;
                        continue;
                    }
                }
            }
            if matches!(
                self.state,
                State::DcsEntry | State::ApcEntry | State::Body | State::BodyEsc
            ) {
                text_start = index + 1;
            }
            index += 1;
        }

        // Fin del bloque: el texto pendiente sale, salvo un ESC final que aún
        // puede abrir una imagen.
        if self.state == State::Esc && self.held.is_empty() && text_start < bytes.len() {
            let end = bytes.len() - 1;
            if end > text_start {
                sink(Segment::Text(&bytes[text_start..end]));
            }
            self.held.push(ESC);
        } else if text_start < bytes.len()
            && !matches!(
                self.state,
                State::DcsEntry | State::ApcEntry | State::Body | State::BodyEsc
            )
        {
            sink(Segment::Text(&bytes[text_start..]));
        }
    }

    /// Entrega como texto los bytes retenidos (no eran una imagen).
    fn flush_held(&mut self, sink: &mut impl FnMut(Segment<'_>)) {
        if !self.held.is_empty() {
            sink(Segment::Text(&self.held));
            self.held.clear();
        }
    }

    fn open_body(&mut self, kind: BodyKind) {
        self.held.clear();
        self.kind = kind;
        self.body.clear();
        self.overflow = false;
        self.state = State::Body;
    }

    fn push_body(&mut self, byte: u8) {
        if self.body.len() < SEQUENCE_LIMIT {
            self.body.push(byte);
        } else {
            self.overflow = true;
        }
    }

    fn discard_body(&mut self) {
        self.body = Vec::new();
        self.overflow = false;
    }

    fn finish_body(&mut self, sink: &mut impl FnMut(Segment<'_>)) {
        let data = std::mem::take(&mut self.body);
        if std::mem::take(&mut self.overflow) {
            return;
        }
        match self.kind {
            BodyKind::Sixel => sink(Segment::Sixel(data)),
            BodyKind::Kitty => sink(Segment::Kitty(data)),
        }
    }
}

/// `1;2;3` → `[1, 2, 3]`; un parámetro vacío vale 0.
fn parse_params(bytes: &[u8]) -> Vec<u16> {
    if bytes.is_empty() {
        return Vec::new();
    }
    bytes
        .split(|&byte| byte == b';')
        .map(|part| {
            part.iter().fold(0u16, |value, digit| {
                value
                    .saturating_mul(10)
                    .saturating_add(u16::from(digit - b'0'))
            })
        })
        .collect()
}

/// Reconoce las consultas CSI que responde Axfterm.
fn parse_query(params: &[u8], final_byte: u8) -> Option<Query> {
    match (final_byte, params) {
        (b't', b"16") => Some(Query::CellSize),
        (b'S', [b'?', rest @ ..]) if rest.iter().all(|b| matches!(b, b'0'..=b'9' | b';')) => {
            let values = parse_params(rest);
            match values.as_slice() {
                [item @ (1 | 2), action @ (1 | 4), ..] => Some(Query::Graphics {
                    item: *item,
                    action: *action,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
