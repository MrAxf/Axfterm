//! Mensajes del canal: una línea JSON por petición y otra por respuesta.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use zeroize::Zeroizing;

use crate::AskpassError;

/// Versión del protocolo.
const VERSION: u32 = 1;
/// Tamaño máximo de una línea (prompt incluido).
const MAX_LINE_BYTES: u64 = 16 * 1024;

/// Petición del cliente.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Request {
    pub(crate) v: u32,
    pub(crate) token: String,
    pub(crate) prompt: String,
}

impl Request {
    pub(crate) fn new(token: String, prompt: String) -> Self {
        Self {
            v: VERSION,
            token,
            prompt,
        }
    }
}

/// Respuesta del servidor. `answer` solo va si `ok`.
#[derive(Serialize, Deserialize)]
pub(crate) struct Reply {
    pub(crate) ok: bool,
    #[serde(default)]
    pub(crate) answer: String,
}

impl Drop for Reply {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.answer);
    }
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Reply")
            .field("ok", &self.ok)
            .finish_non_exhaustive()
    }
}

/// Escribe un mensaje como una línea, en un búfer que se borra después.
pub(crate) fn write_line(
    writer: &mut impl Write,
    message: &impl Serialize,
) -> Result<(), AskpassError> {
    let mut buffer = Zeroizing::new(Vec::with_capacity(512));
    serde_json::to_writer(&mut *buffer, message).map_err(|_| AskpassError::Protocol)?;
    buffer.push(b'\n');
    writer.write_all(&buffer)?;
    writer.flush()?;
    Ok(())
}

/// Lee una línea acotada y la interpreta.
pub(crate) fn read_line<T: serde::de::DeserializeOwned>(
    reader: &mut impl BufRead,
) -> Result<T, AskpassError> {
    let mut line = Zeroizing::new(Vec::new());
    let read = std::io::Read::take(&mut *reader, MAX_LINE_BYTES).read_until(b'\n', &mut line)?;
    if read == 0 || line.last() != Some(&b'\n') {
        return Err(AskpassError::Protocol);
    }
    let message: T = serde_json::from_slice(&line).map_err(|_| AskpassError::Protocol)?;
    Ok(message)
}

/// `true` si la petición es de una versión que se entiende.
pub(crate) fn supported(request: &Request) -> bool {
    request.v == VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_as_single_lines() {
        let mut wire = Vec::new();
        write_line(
            &mut wire,
            &Request::new("t".into(), "Are you sure (yes/no)?\nfingerprint".into()),
        )
        .expect("escribe");
        assert_eq!(wire.iter().filter(|byte| **byte == b'\n').count(), 1);
        let request: Request = read_line(&mut wire.as_slice()).expect("lee");
        assert!(supported(&request));
        assert!(request.prompt.contains("fingerprint"));
    }

    #[test]
    fn truncated_or_oversized_lines_are_rejected() {
        assert!(read_line::<Request>(&mut &b"{\"v\":1"[..]).is_err());
        let huge = format!("{}\n", "x".repeat(MAX_LINE_BYTES as usize + 10));
        assert!(read_line::<Request>(&mut huge.as_bytes()).is_err());
    }
}
