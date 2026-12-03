//! Detección de URLs web en el texto de una fila (Ctrl+clic).

/// URL encontrada en una fila, con su rango en caracteres.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UrlCandidate {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
}

/// `true` solo para esquemas que se pueden abrir sin riesgo (`http(s)`).
pub(crate) fn is_web_url(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Busca URLs `http(s)://` en `text`, recortando la puntuación final.
pub(crate) fn find_urls(text: &str) -> Vec<UrlCandidate> {
    let chars: Vec<char> = text.chars().collect();
    let mut candidates = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let remaining: String = chars[index..].iter().collect();
        let lower = remaining.to_ascii_lowercase();
        let prefix = if lower.starts_with("https://") {
            "https://"
        } else if lower.starts_with("http://") {
            "http://"
        } else {
            index += 1;
            continue;
        };

        let start = index;
        let mut end = index + prefix.len();
        while end < chars.len() {
            let ch = chars[end];
            if ch.is_whitespace()
                || ch.is_control()
                || matches!(
                    ch,
                    '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}'
                )
            {
                break;
            }
            end += 1;
        }
        while end > start + prefix.len()
            && matches!(chars[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | '…')
        {
            end -= 1;
        }
        if end > start + prefix.len() {
            candidates.push(UrlCandidate {
                start,
                end,
                text: chars[start..end].iter().collect(),
            });
        }
        index = end.max(index + 1);
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_urls_are_openable() {
        assert!(is_web_url("https://example.com"));
        assert!(is_web_url("http://example.com"));
        assert!(is_web_url("HTTPS://EXAMPLE.COM"));
        assert!(!is_web_url("file:///C:/Windows"));
        assert!(!is_web_url("javascript:alert(1)"));
    }

    #[test]
    fn detects_plain_urls() {
        let urls = find_urls("ver https://example.com/x y http://a.test");
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].text, "https://example.com/x");
        assert_eq!(urls[1].text, "http://a.test");
    }

    #[test]
    fn trims_url_punctuation() {
        let urls = find_urls("(https://example.com/x), fin.");
        assert_eq!(urls.len(), 1);
        assert_eq!(urls[0].text, "https://example.com/x");
    }

    #[test]
    fn ignores_incomplete_urls() {
        assert!(find_urls("http://").is_empty());
        assert!(find_urls("https:// ejemplo").is_empty());
    }
}
