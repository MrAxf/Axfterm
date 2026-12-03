//! Textos de detalle de las tarjetas de la sidebar: contexto (perfil, cwd,
//! última actividad) y estado de salida de la terminal. Funciones puras; la
//! vista solo elige el color según [`DetailTone`].

use std::time::Duration;

/// Separador entre las partes de una línea de contexto.
const SEPARATOR: &str = " · ";

/// Actividad del proceso de una terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TabActivity {
    /// El proceso sigue vivo; `idle_for` es el tiempo desde la última salida.
    Running {
        /// Tiempo sin salida, si ya hubo alguna.
        idle_for: Option<Duration>,
    },
    /// El proceso terminó.
    Exited {
        /// Código de salida, si el sistema lo expone.
        code: Option<u32>,
        /// `true` si terminó con éxito.
        success: bool,
    },
    /// No llegó a arrancar o el parser falló.
    Failed,
}

impl TabActivity {
    /// `true` si la terminal ya no tiene proceso vivo.
    pub(crate) fn is_ended(&self) -> bool {
        !matches!(self, Self::Running { .. })
    }
}

/// Tono del texto de actividad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DetailTone {
    /// Información secundaria.
    Subtle,
    /// Terminada sin error.
    Muted,
    /// Salida con error o fallo de arranque.
    Error,
}

/// Tiempo relativo compacto: `ahora`, `hace 3 min`, `hace 2 h`, `hace 3 d`.
pub(crate) fn format_ago(elapsed: Duration) -> String {
    let minutes = elapsed.as_secs() / 60;
    let (hours, days) = (minutes / 60, minutes / (60 * 24));
    if minutes == 0 {
        "ahora".to_owned()
    } else if hours == 0 {
        format!("hace {minutes} min")
    } else if days == 0 {
        format!("hace {hours} h")
    } else {
        format!("hace {days} d")
    }
}

/// Une con « · » las partes presentes y no vacías. `None` si no queda nada.
pub(crate) fn context_line<'a>(parts: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    let parts: Vec<&str> = parts
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(SEPARATOR))
}

/// Texto y tono de la actividad de una terminal sin agente.
pub(crate) fn activity_text(activity: &TabActivity) -> Option<(String, DetailTone)> {
    match activity {
        TabActivity::Running { idle_for } => {
            idle_for.map(|idle| (format_ago(idle), DetailTone::Subtle))
        }
        TabActivity::Exited { success: true, .. } => {
            Some(("Terminado".to_owned(), DetailTone::Muted))
        }
        TabActivity::Exited {
            code: Some(code),
            success: false,
        } => Some((format!("Salió con código {code}"), DetailTone::Error)),
        TabActivity::Exited {
            code: None,
            success: false,
        } => Some(("Salió con error".to_owned(), DetailTone::Error)),
        TabActivity::Failed => Some(("No arrancó".to_owned(), DetailTone::Error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ago_rounds_down_to_the_coarsest_unit() {
        assert_eq!(format_ago(Duration::from_secs(59)), "ahora");
        assert_eq!(format_ago(Duration::from_secs(60)), "hace 1 min");
        assert_eq!(format_ago(Duration::from_secs(59 * 60)), "hace 59 min");
        assert_eq!(format_ago(Duration::from_secs(2 * 3600 + 5)), "hace 2 h");
        assert_eq!(format_ago(Duration::from_secs(3 * 86_400)), "hace 3 d");
    }

    #[test]
    fn context_line_skips_missing_and_empty_parts() {
        assert_eq!(
            context_line([Some("pwsh"), None, Some("./src")]).as_deref(),
            Some("pwsh · ./src")
        );
        assert_eq!(context_line([None, Some("  ")]), None);
        assert_eq!(context_line([Some("ahora")]).as_deref(), Some("ahora"));
    }

    #[test]
    fn activity_reflects_exit_and_failure() {
        assert_eq!(
            activity_text(&TabActivity::Running { idle_for: None }),
            None
        );
        assert_eq!(
            activity_text(&TabActivity::Running {
                idle_for: Some(Duration::from_secs(180))
            }),
            Some(("hace 3 min".to_owned(), DetailTone::Subtle))
        );
        assert_eq!(
            activity_text(&TabActivity::Exited {
                code: Some(0),
                success: true
            }),
            Some(("Terminado".to_owned(), DetailTone::Muted))
        );
        assert_eq!(
            activity_text(&TabActivity::Exited {
                code: Some(1),
                success: false
            }),
            Some(("Salió con código 1".to_owned(), DetailTone::Error))
        );
        assert_eq!(
            activity_text(&TabActivity::Failed),
            Some(("No arrancó".to_owned(), DetailTone::Error))
        );
        assert!(TabActivity::Failed.is_ended());
        assert!(!TabActivity::Running { idle_for: None }.is_ended());
    }
}
