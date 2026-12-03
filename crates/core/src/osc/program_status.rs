//! Protocolo OSC 7501: estado que reporta un programa (agentes de IA).
//!
//! Formato: `OSC 7501 ; clave=valor : clave=valor ... ST`. `title` y `msg`
//! van en base64. Una carga inválida se descarta entera.

use super::is_forbidden_text_character;

/// Respuesta a la consulta de capacidades (`OSC 7501 ; ?`).
pub(super) const PROGRAM_STATUS_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";
const PROGRAM_STATUS_LIMIT: usize = 4096;
const PROGRAM_KEY_LIMIT: usize = 16;

/// Estado reportado por un programa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramState {
    /// En reposo.
    Idle,
    /// Trabajando.
    Working,
    /// Bloqueado esperando al usuario.
    Blocked,
    /// Terminó correctamente.
    Done,
    /// Falló.
    Error,
    /// Retira el registro.
    Clear,
}

/// Registro de estado OSC 7501.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramStatus {
    /// Estado reportado.
    pub state: ProgramState,
    /// Motivo de `blocked`, si es uno conocido.
    pub kind: Option<String>,
    /// Progreso 0–100.
    pub progress: Option<u8>,
    /// Nombre estable del programa.
    pub app: Option<String>,
    /// Etiqueta corta.
    pub title: Option<String>,
    /// Detalle de una línea.
    pub message: Option<String>,
    /// Identificador de registro, si lo trae.
    pub id: Option<String>,
}

/// `true` si la carga es la consulta de capacidades.
pub(super) fn is_program_status_query(payload: &str) -> bool {
    let payload = payload.trim();
    payload == "?" || payload.starts_with("?:")
}

/// Interpreta una carga OSC 7501; `None` si es inválida o no trae `state`.
pub(super) fn parse_program_status(payload: &str) -> Option<ProgramStatus> {
    let payload = payload.trim();
    if payload.is_empty() || payload.len() > PROGRAM_STATUS_LIMIT {
        return None;
    }
    let mut status = ProgramStatus {
        state: ProgramState::Idle,
        kind: None,
        progress: None,
        app: None,
        title: None,
        message: None,
        id: None,
    };
    let mut state: Option<ProgramState> = None;

    for pair in payload.split(':') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.len() > PROGRAM_KEY_LIMIT {
            return None;
        }
        match key {
            "state" => {
                state = match value {
                    "idle" => Some(ProgramState::Idle),
                    "working" => Some(ProgramState::Working),
                    "blocked" => Some(ProgramState::Blocked),
                    "done" => Some(ProgramState::Done),
                    "error" => Some(ProgramState::Error),
                    "clear" => Some(ProgramState::Clear),
                    _ => None,
                };
            }
            "kind" => {
                status.kind = match value {
                    "permission" | "question" | "auth" => Some(value.to_owned()),
                    _ => None,
                };
            }
            "progress" => {
                status.progress = value.parse::<u8>().ok().filter(|value| *value <= 100);
            }
            "app" => status.app = valid_app(value),
            "title" => match decode_text(value, 256, 192) {
                Ok(text) => status.title = text,
                Err(()) => return None,
            },
            "msg" => match decode_text(value, 2732, 2048) {
                Ok(text) => status.message = text,
                Err(()) => return None,
            },
            "id" => match parse_id(value) {
                Ok(id) => status.id = id,
                Err(()) => return None,
            },
            _ => {}
        }
    }

    let state = state?;
    status.state = state;
    Some(status)
}

fn valid_app(value: &str) -> Option<String> {
    if value.is_empty() || value.len() > 32 {
        return None;
    }
    value
        .chars()
        .all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '+' | '-')
        })
        .then(|| value.to_owned())
}

fn parse_id(value: &str) -> Result<Option<String>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > 128 {
        return Err(());
    }
    let segments: Vec<&str> = value.split('/').collect();
    if segments.len() > 8 {
        return Err(());
    }
    for segment in &segments {
        if segment.is_empty() || segment.len() > 32 {
            return Err(());
        }
        let valid = segment.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '_' | '.' | ',' | '+' | '=' | '-')
        });
        if !valid {
            return Err(());
        }
    }
    Ok(Some(value.to_owned()))
}

fn decode_text(
    value: &str,
    encoded_limit: usize,
    decoded_limit: usize,
) -> Result<Option<String>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > encoded_limit {
        return Err(());
    }
    let decoded = base64_decode(value).ok_or(())?;
    if decoded.len() > decoded_limit {
        return Err(());
    }
    let text = String::from_utf8(decoded).map_err(|_| ())?;
    if text.chars().any(is_forbidden_text_character) {
        return Err(());
    }
    Ok((!text.is_empty()).then_some(text))
}

fn base64_decode(value: &str) -> Option<Vec<u8>> {
    let bytes = value.as_bytes();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut output = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0u8;
    let mut padded = false;
    for &byte in bytes {
        if byte == b'=' {
            padded = true;
            continue;
        }
        if padded {
            return None;
        }
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    Some(output)
}
