//! Notificaciones de aplicación (OSC 9/777/1337) y directorio actual (OSC 7).

use super::is_forbidden_text_character;
use std::path::PathBuf;

/// Texto de una notificación; `None` si la OSC no es una notificación.
pub(super) fn notification_text(code: u32, payload: &str) -> Option<String> {
    let text = match code {
        9 => {
            // OSC 9;4 es progreso de ConEmu, no una notificación.
            if payload.trim_start().starts_with("4;") {
                return None;
            }
            payload
        }
        777 => {
            let mut parts = payload.split(';');
            let _kind = parts.next();
            let title = parts.next().unwrap_or_default();
            let body = parts.next().unwrap_or_default();
            if body.is_empty() { title } else { body }
        }
        1337 => {
            let payload = payload
                .strip_prefix("Notify=")
                .or_else(|| payload.strip_prefix("Notification="))
                .unwrap_or_default();
            payload.rsplit_once(';').map_or(payload, |(_, body)| body)
        }
        _ => return None,
    };
    let text: String = text
        .chars()
        .filter(|character| !is_forbidden_text_character(*character))
        .take(2048)
        .collect();
    Some(text.trim().to_owned())
}

/// Convierte la URI `file://` de OSC 7 en una ruta local.
pub(super) fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let decoded = percent_decode(rest);

    #[cfg(windows)]
    {
        let decoded = decoded.strip_prefix("localhost").unwrap_or(&decoded);
        let decoded = decoded.strip_prefix('/').unwrap_or(decoded);
        // `file:///C:/...` llega como `/C:/...`; `file://server/share` como
        // `server/share` y se convierte en UNC.
        let looks_like_drive = decoded.as_bytes().get(1).is_some_and(|&byte| byte == b':');
        if looks_like_drive {
            return Some(PathBuf::from(decoded.replace('/', "\\")));
        }
        Some(PathBuf::from(format!(r"\\{}", decoded.replace('/', "\\"))))
    }
    #[cfg(not(windows))]
    {
        Some(PathBuf::from(decoded))
    }
}

/// Decodifica `%XX`; las secuencias inválidas se dejan tal cual.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
        {
            decoded.push(high * 16 + low);
            index += 3;
            continue;
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
