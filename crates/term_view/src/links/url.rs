//! URLs en texto plano: `http(s)://` (navegador) y `file://` (ruta local).

use super::{LinkKind, LinkMatch, PathLink};

/// Esquemas reconocidos en texto plano.
const SCHEMES: &[&str] = &["https://", "http://", "file://"];

/// Caracteres que terminan una URL.
fn ends_url(ch: char) -> bool {
    ch.is_whitespace()
        || ch.is_control()
        || matches!(
            ch,
            '<' | '>' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}'
        )
}

/// `true` solo para esquemas que se pueden abrir sin riesgo (`http(s)`).
pub(crate) fn is_web_url(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Convierte una URI de enlace (OSC 8 o texto) en un tipo de enlace: web o
/// `file://`. Cualquier otro esquema no se abre.
pub(crate) fn uri_kind(uri: &str) -> Option<LinkKind> {
    if is_web_url(uri) {
        return Some(LinkKind::Url(uri.to_owned()));
    }
    let lower = uri.to_ascii_lowercase();
    if !lower.starts_with("file://") {
        return None;
    }
    // `file://` admite `#L42` como posición de línea en algunas herramientas.
    let (uri, line) = match uri.rsplit_once("#L") {
        Some((head, line)) if line.parse::<u32>().is_ok() => (head, line.parse().ok()),
        _ => (uri, None),
    };
    let path = axf_core::file_uri_to_path(&format!("file://{}", &uri["file://".len()..]))?;
    Some(LinkKind::Path(PathLink {
        raw: path.to_string_lossy().into_owned(),
        line,
        column: None,
    }))
}

/// Busca URLs en `chars`, recortando la puntuación final.
pub(super) fn find_urls(chars: &[char]) -> Vec<LinkMatch> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let Some(prefix) = SCHEMES
            .iter()
            .find(|scheme| starts_with_ignore_case(&chars[index..], scheme))
        else {
            index += 1;
            continue;
        };
        let start = index;
        let body = index + prefix.len();
        let mut end = body;
        while end < chars.len() && !ends_url(chars[end]) {
            end += 1;
        }
        while end > body && matches!(chars[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | '…') {
            end -= 1;
        }
        if end > body {
            let text: String = chars[start..end].iter().collect();
            if let Some(kind) = uri_kind(&text) {
                found.push(LinkMatch { start, end, kind });
            }
        }
        index = end.max(index + 1);
    }
    found
}

fn starts_with_ignore_case(chars: &[char], prefix: &str) -> bool {
    let mut chars = chars.iter();
    prefix.chars().all(|expected| {
        chars
            .next()
            .is_some_and(|ch| ch.eq_ignore_ascii_case(&expected))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        find_urls(&chars)
            .into_iter()
            .map(|found| chars[found.start..found.end].iter().collect())
            .collect()
    }

    #[test]
    fn only_web_urls_are_openable() {
        assert!(is_web_url("https://example.com"));
        assert!(is_web_url("http://example.com"));
        assert!(is_web_url("HTTPS://EXAMPLE.COM"));
        assert!(!is_web_url("file:///C:/Windows"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert_eq!(uri_kind("javascript:alert(1)"), None);
    }

    #[test]
    fn detects_plain_urls() {
        assert_eq!(
            urls("ver https://example.com/x y http://a.test"),
            ["https://example.com/x", "http://a.test"]
        );
    }

    #[test]
    fn trims_url_punctuation() {
        assert_eq!(
            urls("(https://example.com/x), fin."),
            ["https://example.com/x"]
        );
    }

    #[test]
    fn ignores_incomplete_urls() {
        assert!(urls("http://").is_empty());
        assert!(urls("https:// ejemplo").is_empty());
    }

    #[test]
    fn file_uris_become_paths() {
        let chars: Vec<char> = "abre file:///C:/x/a%20b.txt ya".chars().collect();
        let found = find_urls(&chars);
        assert_eq!(found.len(), 1);
        let LinkKind::Path(path) = &found[0].kind else {
            panic!("se esperaba una ruta");
        };
        #[cfg(windows)]
        assert_eq!(path.raw, r"C:\x\a b.txt");
        #[cfg(not(windows))]
        assert_eq!(path.raw, "/C:/x/a b.txt");
    }
}
