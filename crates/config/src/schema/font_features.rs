//! Features OpenType de la fuente del terminal (`[terminal] font_features`).
//!
//! Cada entrada es una etiqueta de 4 caracteres con valor opcional:
//! `"ss01"` y `"zero"` activan (= 1), `"cv05=2"` elige una variante y
//! `"-calt"` desactiva (= 0).

/// Máximo de entradas en `terminal.font_features`.
pub const MAX_FONT_FEATURES: usize = 32;

/// Interpreta una entrada de `font_features` como `(etiqueta, valor)`.
///
/// `None` si la etiqueta no tiene exactamente 4 caracteres ASCII gráficos o el
/// valor no es un entero.
pub fn parse_font_feature(entry: &str) -> Option<(String, u32)> {
    let entry = entry.trim();
    let (tag, value) = if let Some(tag) = entry.strip_prefix('-') {
        (tag, 0)
    } else if let Some((tag, value)) = entry.split_once('=') {
        (tag.trim(), value.trim().parse().ok()?)
    } else {
        (entry, 1)
    };
    let valid = tag.len() == 4 && tag.bytes().all(|byte| byte.is_ascii_graphic());
    valid.then(|| (tag.to_owned(), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_feature_entries() {
        let cases: &[(&str, Option<(&str, u32)>)] = &[
            ("ss01", Some(("ss01", 1))),
            (" zero ", Some(("zero", 1))),
            ("cv05=2", Some(("cv05", 2))),
            ("cv05 = 3", Some(("cv05", 3))),
            ("-calt", Some(("calt", 0))),
            ("liga=0", Some(("liga", 0))),
            ("", None),
            ("ss1", None),
            ("ss001", None),
            ("ss01=x", None),
            ("ss01=-1", None),
            ("s s1", None),
            ("ñañá", None),
        ];
        for (entry, expected) in cases {
            let parsed = parse_font_feature(entry);
            let expected = expected.map(|(tag, value)| (tag.to_owned(), value));
            assert_eq!(parsed, expected, "{entry:?}");
        }
    }
}
