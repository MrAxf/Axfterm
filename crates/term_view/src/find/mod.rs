//! Búsqueda en el scrollback (M15).
//!
//! - `bar`: `FindBar`, la barra flotante con su propia entidad.
//!
//! El motor busca en el hilo parser (`axf_core::engine::search`); la vista
//! (`view/find.rs`) conecta la barra con el motor y el elemento pinta los
//! resaltados (`element/search.rs`).

mod bar;

pub(crate) use bar::{FindBar, FindBarEvent};

use axf_core::SearchStatus;

/// Texto del contador de la barra.
pub(crate) fn status_label(status: Option<&SearchStatus>, has_text: bool) -> String {
    if !has_text {
        return String::new();
    }
    let Some(status) = status else {
        return "Buscando…".into();
    };
    if let Some(error) = &status.error {
        return error.clone();
    }
    if status.total == 0 {
        return "Sin resultados".into();
    }
    let plus = if status.capped { "+" } else { "" };
    match status.index {
        Some(index) => format!("{} de {}{plus}", index + 1, status.total),
        None if status.total == 1 && !status.capped => "1 resultado".into(),
        None => format!("{}{plus} resultados", status.total),
    }
}

#[cfg(test)]
mod tests {
    use super::status_label;
    use axf_core::SearchStatus;

    fn status(index: Option<usize>, total: usize, capped: bool) -> SearchStatus {
        SearchStatus {
            index,
            total,
            capped,
            ..SearchStatus::default()
        }
    }

    #[test]
    fn contador() {
        assert_eq!(status_label(None, false), "");
        assert_eq!(status_label(None, true), "Buscando…");
        assert_eq!(
            status_label(Some(&status(None, 0, false)), true),
            "Sin resultados"
        );
        assert_eq!(
            status_label(Some(&status(Some(2), 27, false)), true),
            "3 de 27"
        );
        assert_eq!(
            status_label(Some(&status(Some(0), 10_000, true)), true),
            "1 de 10000+"
        );
        assert_eq!(
            status_label(Some(&status(None, 1, false)), true),
            "1 resultado"
        );
        assert_eq!(
            status_label(Some(&status(None, 5, false)), true),
            "5 resultados"
        );
        let error = SearchStatus {
            error: Some("Expresión regular no válida".into()),
            ..SearchStatus::default()
        };
        assert_eq!(
            status_label(Some(&error), true),
            "Expresión regular no válida"
        );
    }
}
