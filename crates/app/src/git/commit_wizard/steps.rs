//! Pasos, campos y problemas del asistente de commit (sin GPUI).

use axf_git::conventional::{BREAKING_TOKEN, ConventionalCommit};

/// Pasos del asistente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Tipo e icono.
    Type,
    /// Ámbito, descripción y cuerpo.
    Message,
    /// Cambio incompatible y footers.
    Details,
}

/// `(paso, título, subtítulo)`.
const STEPS: [(Step, &str, &str); 3] = [
    (Step::Type, "Tipo", "Qué clase de cambio es"),
    (Step::Message, "Mensaje", "Qué cambia y por qué"),
    (
        Step::Details,
        "Detalles",
        "Incompatibilidades y referencias",
    ),
];

impl Step {
    pub(super) const ALL: [Self; 3] = [Self::Type, Self::Message, Self::Details];

    pub(super) fn index(self) -> usize {
        STEPS
            .iter()
            .position(|(step, ..)| *step == self)
            .unwrap_or(0)
    }

    pub(super) fn title(self) -> &'static str {
        STEPS[self.index()].1
    }

    pub(super) fn subtitle(self) -> &'static str {
        STEPS[self.index()].2
    }

    pub(super) fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub(super) fn previous(self) -> Option<Self> {
        Self::ALL.get(self.index().checked_sub(1)?).copied()
    }
}

/// Control del asistente que puede tener el foco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Scope,
    Description,
    Body,
    /// Interruptor de cambio incompatible.
    Breaking,
    Note,
    /// Token del footer `n`.
    Token(usize),
    /// Valor del footer `n`.
    Value(usize),
}

impl Field {
    pub(super) fn step(self) -> Step {
        match self {
            Self::Scope | Self::Description | Self::Body => Step::Message,
            Self::Breaking | Self::Note | Self::Token(_) | Self::Value(_) => Step::Details,
        }
    }

    /// Campos de `step` en el orden de Tab.
    pub(super) fn of(step: Step, breaking: bool, footers: usize) -> Vec<Self> {
        match step {
            Step::Type => Vec::new(),
            Step::Message => vec![Self::Scope, Self::Description, Self::Body],
            Step::Details => std::iter::once(Self::Breaking)
                .chain(breaking.then_some(Self::Note))
                .chain((0..footers).flat_map(|index| [Self::Token(index), Self::Value(index)]))
                .collect(),
        }
    }
}

/// Lo que impide confirmar, en su campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Problem {
    pub(super) field: Field,
    pub(super) message: String,
}

/// Primer problema del borrador. Mismas reglas que
/// [`ConventionalCommit::validate`], pero dice en qué campo está.
pub(super) fn problem(draft: &ConventionalCommit) -> Option<Problem> {
    let found = |field, message: String| Some(Problem { field, message });
    if draft
        .scope
        .trim()
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '(' | ')' | ':'))
    {
        return found(
            Field::Scope,
            "El ámbito no admite espacios, paréntesis ni :".to_owned(),
        );
    }
    if draft.description.trim().is_empty() {
        return found(Field::Description, "Falta la descripción".to_owned());
    }
    for (index, footer) in draft.footers.iter().enumerate() {
        let (token, value) = (footer.token.trim(), footer.value.trim());
        match (token.is_empty(), value.is_empty()) {
            (true, true) => {}
            (true, false) => {
                return found(
                    Field::Token(index),
                    "Cada footer necesita token y valor".to_owned(),
                );
            }
            (false, true) => {
                return found(
                    Field::Value(index),
                    "Cada footer necesita token y valor".to_owned(),
                );
            }
            (false, false) => {
                if token != BREAKING_TOKEN && token.chars().any(|c| c.is_whitespace() || c == ':') {
                    return found(
                        Field::Token(index),
                        format!("El token «{token}» no puede tener espacios (usa -)"),
                    );
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::Footer;

    fn footer(token: &str, value: &str) -> Footer {
        Footer {
            token: token.into(),
            value: value.into(),
        }
    }

    #[test]
    fn steps_walk_in_order() {
        assert_eq!(Step::Type.previous(), None);
        assert_eq!(Step::Type.next(), Some(Step::Message));
        assert_eq!(Step::Message.next(), Some(Step::Details));
        assert_eq!(Step::Details.next(), None);
        assert_eq!(Step::Details.previous(), Some(Step::Message));
        assert_eq!(Step::Details.title(), "Detalles");
    }

    #[test]
    fn tab_order_follows_the_screen() {
        assert_eq!(
            Field::of(Step::Details, true, 1),
            [
                Field::Breaking,
                Field::Note,
                Field::Token(0),
                Field::Value(0)
            ]
        );
        assert_eq!(Field::of(Step::Details, false, 0), [Field::Breaking]);
        for step in Step::ALL {
            assert!(Field::of(step, true, 2).iter().all(|f| f.step() == step));
        }
    }

    #[test]
    fn problems_point_at_their_field_and_match_the_validation() {
        let base = ConventionalCommit {
            kind: "feat".into(),
            description: "algo".into(),
            ..ConventionalCommit::default()
        };
        let cases = [
            (base.clone(), None),
            (
                ConventionalCommit {
                    scope: "a b".into(),
                    ..base.clone()
                },
                Some(Field::Scope),
            ),
            (
                ConventionalCommit {
                    description: "  ".into(),
                    ..base.clone()
                },
                Some(Field::Description),
            ),
            (
                ConventionalCommit {
                    footers: vec![footer("", ""), footer("Refs", "")],
                    ..base.clone()
                },
                Some(Field::Value(1)),
            ),
            (
                ConventionalCommit {
                    footers: vec![footer("", "#1")],
                    ..base.clone()
                },
                Some(Field::Token(0)),
            ),
            (
                ConventionalCommit {
                    footers: vec![footer("Closes issue", "#1")],
                    ..base.clone()
                },
                Some(Field::Token(0)),
            ),
            (
                ConventionalCommit {
                    footers: vec![footer("", ""), footer(BREAKING_TOKEN, "quita /v1")],
                    ..base
                },
                None,
            ),
        ];
        for (draft, field) in cases {
            assert_eq!(problem(&draft).map(|problem| problem.field), field);
            assert_eq!(draft.is_valid(), field.is_none(), "{draft:?}");
        }
    }
}
