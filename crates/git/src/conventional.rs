//! Mensajes de commit según Conventional Commits 1.0.0
//! (<https://www.conventionalcommits.org/es/v1.0.0/>).
//!
//! ```text
//! <tipo>[(ámbito)][!]: <descripción>
//!
//! [cuerpo]
//!
//! [footers]
//! ```
//!
//! Un cambio incompatible se marca con `!` en la cabecera y, si hay nota,
//! con el footer `BREAKING CHANGE: <nota>`.
//!
//! Opcionalmente, un gitmoji (<https://gitmoji.dev>) va tras los dos puntos
//! (`feat(api): ✨ nuevo endpoint`): así el mensaje sigue siendo
//! Conventional Commits válido para commitlint y semantic-release.

/// Tipos habituales: `(tipo, descripción)`. La especificación admite otros;
/// estos son los que ofrece el asistente.
pub const COMMIT_TYPES: &[(&str, &str)] = &[
    ("feat", "Nueva funcionalidad (MINOR)"),
    ("fix", "Corrección de un error (PATCH)"),
    ("docs", "Solo documentación"),
    ("style", "Formato sin cambios de significado"),
    ("refactor", "Ni corrige ni añade funcionalidad"),
    ("perf", "Mejora de rendimiento"),
    ("test", "Añade o corrige tests"),
    ("build", "Sistema de build o dependencias"),
    ("ci", "Configuración de integración continua"),
    ("chore", "Tareas que no tocan código ni tests"),
    ("revert", "Revierte un commit anterior"),
];

/// Un gitmoji: emoji, código y para qué sirve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gitmoji {
    /// Emoji que se escribe en el mensaje.
    pub emoji: &'static str,
    /// Código de gitmoji.dev (`:sparkles:`).
    pub code: &'static str,
    /// Descripción para el usuario.
    pub description: &'static str,
}

const fn gitmoji(emoji: &'static str, code: &'static str, description: &'static str) -> Gitmoji {
    Gitmoji {
        emoji,
        code,
        description,
    }
}

/// Gitmojis que ofrece el asistente, los más habituales primero.
pub const GITMOJIS: &[Gitmoji] = &[
    gitmoji("✨", ":sparkles:", "Nueva funcionalidad"),
    gitmoji("🐛", ":bug:", "Corrige un error"),
    gitmoji("🚑️", ":ambulance:", "Arreglo urgente"),
    gitmoji("📝", ":memo:", "Documentación"),
    gitmoji("🎨", ":art:", "Estructura o formato del código"),
    gitmoji("💄", ":lipstick:", "Interfaz y estilos"),
    gitmoji("♻️", ":recycle:", "Refactorización"),
    gitmoji("⚡️", ":zap:", "Rendimiento"),
    gitmoji("✅", ":white_check_mark:", "Tests"),
    gitmoji("📦️", ":package:", "Build o paquetes"),
    gitmoji("⬆️", ":arrow_up:", "Actualiza dependencias"),
    gitmoji("➕", ":heavy_plus_sign:", "Añade una dependencia"),
    gitmoji("👷", ":construction_worker:", "Integración continua"),
    gitmoji("🔧", ":wrench:", "Configuración"),
    gitmoji("🔨", ":hammer:", "Scripts de desarrollo"),
    gitmoji("⏪️", ":rewind:", "Revierte cambios"),
    gitmoji("🔥", ":fire:", "Elimina código o archivos"),
    gitmoji("💥", ":boom:", "Cambio incompatible"),
    gitmoji("🔒️", ":lock:", "Seguridad"),
    gitmoji("🚀", ":rocket:", "Despliegue o versión"),
    gitmoji("🌐", ":globe_with_meridians:", "Traducciones"),
    gitmoji("🏷️", ":label:", "Tipos"),
    gitmoji("🗃️", ":card_file_box:", "Base de datos"),
    gitmoji("🚧", ":construction:", "Trabajo en curso"),
];

/// Tipo de commit → gitmoji que se sugiere.
const SUGGESTED: &[(&str, &str)] = &[
    ("feat", ":sparkles:"),
    ("fix", ":bug:"),
    ("docs", ":memo:"),
    ("style", ":art:"),
    ("refactor", ":recycle:"),
    ("perf", ":zap:"),
    ("test", ":white_check_mark:"),
    ("build", ":package:"),
    ("ci", ":construction_worker:"),
    ("chore", ":wrench:"),
    ("revert", ":rewind:"),
];

/// Índice en [`GITMOJIS`] del gitmoji sugerido para `kind`.
pub fn suggested_gitmoji(kind: &str) -> Option<usize> {
    let code = SUGGESTED
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, code)| *code)?;
    GITMOJIS.iter().position(|gitmoji| gitmoji.code == code)
}

/// Token del footer de cambio incompatible.
pub const BREAKING_TOKEN: &str = "BREAKING CHANGE";

/// Longitud recomendada de la cabecera.
pub const HEADER_LIMIT: usize = 72;

/// Un footer `Token: valor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footer {
    /// Token (`Refs`, `Reviewed-by`…): sin espacios, con `-`.
    pub token: String,
    /// Valor.
    pub value: String,
}

/// Borrador de un commit convencional.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConventionalCommit {
    /// Tipo (`feat`, `fix`…).
    pub kind: String,
    /// Ámbito opcional (`parser`).
    pub scope: String,
    /// Gitmoji opcional, delante de la descripción.
    pub emoji: String,
    /// Descripción corta de la cabecera.
    pub description: String,
    /// Cuerpo libre opcional.
    pub body: String,
    /// Cambio incompatible: añade `!` a la cabecera.
    pub breaking: bool,
    /// Nota del cambio incompatible (footer `BREAKING CHANGE`); opcional.
    pub breaking_note: String,
    /// Footers adicionales; los vacíos se ignoran.
    pub footers: Vec<Footer>,
}

/// Gravedad de un problema del borrador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Impide confirmar: el mensaje no cumple la especificación.
    Error,
    /// Recomendación; se puede confirmar igualmente.
    Warning,
}

/// Problema del borrador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Gravedad.
    pub severity: Severity,
    /// Texto para el usuario.
    pub message: String,
}

impl Issue {
    fn error(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            message: message.into(),
        }
    }

    fn warning(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            message: message.into(),
        }
    }
}

impl ConventionalCommit {
    /// Cabecera: `tipo(ámbito)!: descripción`.
    pub fn header(&self) -> String {
        let mut header = self.kind.trim().to_owned();
        let scope = self.scope.trim();
        if !scope.is_empty() {
            header.push('(');
            header.push_str(scope);
            header.push(')');
        }
        if self.breaking {
            header.push('!');
        }
        header.push_str(": ");
        let emoji = self.emoji.trim();
        if !emoji.is_empty() {
            header.push_str(emoji);
            header.push(' ');
        }
        header.push_str(self.description.trim());
        header
    }

    /// Footers que se escriben, con `BREAKING CHANGE` primero.
    fn footer_lines(&self) -> Vec<String> {
        let note = self.breaking_note.trim();
        let breaking =
            (self.breaking && !note.is_empty()).then(|| format!("{BREAKING_TOKEN}: {note}"));
        breaking
            .into_iter()
            .chain(self.footers.iter().filter_map(|footer| {
                let token = footer.token.trim();
                let value = footer.value.trim();
                (!token.is_empty() || !value.is_empty()).then(|| format!("{token}: {value}"))
            }))
            .collect()
    }

    /// Mensaje completo, listo para `git commit -F -`.
    pub fn message(&self) -> String {
        let mut message = self.header();
        let body = self.body.trim();
        if !body.is_empty() {
            message.push_str("\n\n");
            message.push_str(body);
        }
        let footers = self.footer_lines();
        if !footers.is_empty() {
            message.push_str("\n\n");
            message.push_str(&footers.join("\n"));
        }
        message.push('\n');
        message
    }

    /// Problemas del borrador, errores primero.
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let kind = self.kind.trim();
        if kind.is_empty() {
            issues.push(Issue::error("Falta el tipo"));
        } else if !kind.chars().all(|c| c.is_alphanumeric() || c == '-') {
            issues.push(Issue::error("El tipo solo admite letras, números y -"));
        }
        let scope = self.scope.trim();
        if scope
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '(' | ')' | ':'))
        {
            issues.push(Issue::error(
                "El ámbito no admite espacios, paréntesis ni :",
            ));
        }
        let description = self.description.trim();
        if description.is_empty() {
            issues.push(Issue::error("Falta la descripción"));
        } else if description.contains('\n') {
            issues.push(Issue::error("La descripción debe ser de una línea"));
        }
        for footer in &self.footers {
            let token = footer.token.trim();
            let value = footer.value.trim();
            if token.is_empty() && value.is_empty() {
                continue;
            }
            if token.is_empty() || value.is_empty() {
                issues.push(Issue::error("Cada footer necesita token y valor"));
            } else if token != BREAKING_TOKEN
                && token.chars().any(|c| c.is_whitespace() || c == ':')
            {
                issues.push(Issue::error(format!(
                    "El token «{token}» no puede tener espacios (usa -)"
                )));
            }
        }
        let header = self.header().chars().count();
        if header > HEADER_LIMIT {
            issues.push(Issue::warning(format!(
                "La cabecera tiene {header} caracteres (recomendado ≤ {HEADER_LIMIT})"
            )));
        }
        if description.ends_with('.') {
            issues.push(Issue::warning("La descripción no suele acabar en punto"));
        }
        if self.breaking && self.breaking_note.trim().is_empty() {
            issues.push(Issue::warning(
                "Sin nota, la descripción explica el cambio incompatible",
            ));
        }
        issues.sort_by_key(|issue| issue.severity != Severity::Error);
        issues
    }

    /// `true` si no hay errores.
    pub fn is_valid(&self) -> bool {
        self.validate()
            .iter()
            .all(|issue| issue.severity != Severity::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(kind: &str, description: &str) -> ConventionalCommit {
        ConventionalCommit {
            kind: kind.into(),
            description: description.into(),
            ..ConventionalCommit::default()
        }
    }

    #[test]
    fn minimal_header() {
        let commit = draft("fix", "evita el pánico al cerrar");
        assert_eq!(commit.message(), "fix: evita el pánico al cerrar\n");
        assert!(commit.is_valid());
    }

    #[test]
    fn scope_breaking_body_and_footers() {
        let commit = ConventionalCommit {
            kind: "feat".into(),
            scope: " api ".into(),
            emoji: String::new(),
            description: "nuevo endpoint ".into(),
            body: "\nExplicación larga.\n\nSegundo párrafo.\n".into(),
            breaking: true,
            breaking_note: "quita /v1".into(),
            footers: vec![
                Footer {
                    token: "Refs".into(),
                    value: "#123".into(),
                },
                Footer::default(),
            ],
        };
        assert_eq!(
            commit.message(),
            "feat(api)!: nuevo endpoint\n\nExplicación larga.\n\nSegundo párrafo.\n\n\
             BREAKING CHANGE: quita /v1\nRefs: #123\n"
        );
        assert!(commit.is_valid());
    }

    #[test]
    fn breaking_without_note_only_marks_header() {
        let commit = ConventionalCommit {
            breaking: true,
            ..draft("refactor", "cambia la API")
        };
        assert_eq!(commit.message(), "refactor!: cambia la API\n");
        assert!(commit.is_valid());
        assert!(
            commit
                .validate()
                .iter()
                .any(|issue| issue.severity == Severity::Warning)
        );
    }

    #[test]
    fn errors() {
        assert!(!draft("", "x").is_valid());
        assert!(!draft("feat", "  ").is_valid());
        assert!(!draft("fe at", "x").is_valid());
        assert!(
            !ConventionalCommit {
                scope: "a b".into(),
                ..draft("feat", "x")
            }
            .is_valid()
        );
        let bad_token = ConventionalCommit {
            footers: vec![Footer {
                token: "Reviewed by".into(),
                value: "Ana".into(),
            }],
            ..draft("feat", "x")
        };
        assert!(!bad_token.is_valid());
        let half = ConventionalCommit {
            footers: vec![Footer {
                token: "Refs".into(),
                value: String::new(),
            }],
            ..draft("feat", "x")
        };
        assert!(!half.is_valid());
    }

    #[test]
    fn warnings_do_not_block() {
        let long = draft("feat", &"x".repeat(80));
        assert!(long.is_valid());
        assert_eq!(long.validate()[0].severity, Severity::Warning);
        assert!(draft("docs", "actualiza el README.").is_valid());
    }

    #[test]
    fn errors_sort_first() {
        let commit = ConventionalCommit {
            scope: "a b".into(),
            ..draft("feat", "termina en punto.")
        };
        let issues = commit.validate();
        assert_eq!(issues[0].severity, Severity::Error);
        assert_eq!(issues.last().map(|i| i.severity), Some(Severity::Warning));
    }

    #[test]
    fn gitmoji_goes_after_the_colon() {
        let commit = ConventionalCommit {
            scope: "api".into(),
            emoji: "✨".into(),
            ..draft("feat", "nuevo endpoint")
        };
        assert_eq!(commit.message(), "feat(api): ✨ nuevo endpoint\n");
        assert!(commit.is_valid());
    }

    #[test]
    fn every_type_suggests_a_gitmoji() {
        for (kind, _) in COMMIT_TYPES {
            assert!(suggested_gitmoji(kind).is_some(), "{kind}");
        }
        assert_eq!(
            suggested_gitmoji("feat").map(|i| GITMOJIS[i].emoji),
            Some("✨")
        );
        assert_eq!(suggested_gitmoji("nope"), None);
    }

    #[test]
    fn known_types_are_valid() {
        for (kind, _) in COMMIT_TYPES {
            assert!(draft(kind, "x").is_valid());
        }
    }
}
