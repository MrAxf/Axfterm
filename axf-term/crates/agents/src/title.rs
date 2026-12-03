//! Pistas en el título de la ventana (OSC 0/2) que delatan el estado de un
//! agente que no habla OSC 7501.
//!
//! Las reglas son datos del [`AgentSpec`](crate::AgentSpec); aquí solo vive el
//! clasificador puro.

/// Qué indica un título que coincide con una regla.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleSignal {
    /// El agente está procesando.
    Working,
    /// El agente espera una decisión del usuario (permiso, pregunta).
    NeedsAttention,
    /// El agente espera el siguiente prompt.
    Idle,
}

/// Patrón sobre el título, evaluado tras recortar espacios iniciales.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TitleMatch {
    /// El primer carácter es uno de estos.
    LeadingChar(String),
    /// El primer carácter está en el rango inclusivo.
    LeadingRange(char, char),
    /// El título empieza por este texto.
    Prefix(String),
    /// El título contiene este texto (sin distinguir mayúsculas ASCII).
    Contains(String),
}

impl TitleMatch {
    /// `true` si el título coincide.
    pub fn matches(&self, title: &str) -> bool {
        let title = title.trim_start();
        match self {
            Self::LeadingChar(chars) => title
                .chars()
                .next()
                .is_some_and(|first| chars.contains(first)),
            Self::LeadingRange(low, high) => title
                .chars()
                .next()
                .is_some_and(|first| (*low..=*high).contains(&first)),
            Self::Prefix(prefix) => !prefix.is_empty() && title.starts_with(prefix.as_str()),
            Self::Contains(needle) => {
                !needle.is_empty()
                    && title
                        .to_ascii_lowercase()
                        .contains(&needle.to_ascii_lowercase())
            }
        }
    }
}

/// Regla: si el título coincide, el agente está en `signal`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TitleRule {
    /// Patrón.
    pub pattern: TitleMatch,
    /// Estado que indica.
    pub signal: TitleSignal,
}

impl TitleRule {
    /// Regla nueva.
    pub fn new(pattern: TitleMatch, signal: TitleSignal) -> Self {
        Self { pattern, signal }
    }
}

/// Clasifica un título con las reglas de un agente; gana la primera que
/// coincide. Un título vacío o sin coincidencias no aporta señal.
pub fn classify_title(rules: &[TitleRule], title: &str) -> Option<TitleSignal> {
    if title.trim().is_empty() {
        return None;
    }
    rules
        .iter()
        .find(|rule| rule.pattern.matches(title))
        .map(|rule| rule.signal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentKind, AgentRegistry};

    fn claude_rules() -> Vec<TitleRule> {
        AgentRegistry::default()
            .get(&AgentKind::new("claude-code"))
            .map(|spec| spec.title_hints.clone())
            .unwrap_or_default()
    }

    #[test]
    fn claude_code_spinner_means_working_and_asterisk_idle() {
        let rules = claude_rules();
        assert!(!rules.is_empty());
        assert_eq!(
            classify_title(&rules, "✳ Claude Code"),
            Some(TitleSignal::Idle)
        );
        for frame in ["⠂ Refactor", "⠐ Refactor", "✢ x", "✶ x", "✻ x", "✽ x"] {
            assert_eq!(
                classify_title(&rules, frame),
                Some(TitleSignal::Working),
                "{frame}"
            );
        }
        assert_eq!(classify_title(&rules, "pwsh"), None);
        assert_eq!(classify_title(&rules, "   "), None);
    }

    #[test]
    fn patterns_match_as_documented() {
        assert!(TitleMatch::LeadingChar("ab".into()).matches("  b-title"));
        assert!(!TitleMatch::LeadingChar("ab".into()).matches("c a"));
        assert!(TitleMatch::LeadingRange('\u{2800}', '\u{28FF}').matches("⠋ x"));
        assert!(TitleMatch::Prefix("[?]".into()).matches("[?] Permiso"));
        assert!(!TitleMatch::Prefix(String::new()).matches("x"));
        assert!(TitleMatch::Contains("waiting".into()).matches("Agent WAITING"));
        assert!(!TitleMatch::Contains(String::new()).matches("x"));
    }

    #[test]
    fn first_matching_rule_wins() {
        let rules = vec![
            TitleRule::new(
                TitleMatch::Contains("input".into()),
                TitleSignal::NeedsAttention,
            ),
            TitleRule::new(TitleMatch::LeadingChar("*".into()), TitleSignal::Working),
        ];
        assert_eq!(
            classify_title(&rules, "* needs input"),
            Some(TitleSignal::NeedsAttention)
        );
        assert_eq!(classify_title(&rules, "* busy"), Some(TitleSignal::Working));
    }
}
