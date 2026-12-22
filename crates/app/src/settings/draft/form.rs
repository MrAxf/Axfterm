//! Formularios de perfil y de regla de apertura: datos en edición y su
//! validación por campo, para que el error salga junto a lo que hay que
//! corregir. Sin GPUI.

use axf_config::{FileAction, FileRule, Profile};

/// Datos de un perfil en edición.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProfileForm {
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) icon: Option<String>,
}

impl ProfileForm {
    pub(crate) fn from_profile(profile: &Profile) -> Self {
        Self {
            name: profile.name.clone(),
            command: profile.command.clone(),
            icon: profile.icon.clone(),
        }
    }

    pub(super) fn check(&self) -> Result<(), FormError> {
        if self.name.trim().is_empty() {
            return Err(FormError::new(
                FormField::Name,
                "Ponle un nombre al perfil.",
            ));
        }
        if self.command.trim().is_empty() {
            return Err(FormError::new(FormField::Command, "Escribe el comando."));
        }
        Ok(())
    }
}

/// Datos de una regla en edición.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RuleForm {
    pub(crate) name: String,
    pub(crate) patterns: Vec<String>,
    pub(crate) actions: Vec<FileAction>,
}

impl RuleForm {
    pub(crate) fn from_rule(rule: &FileRule) -> Self {
        Self {
            name: rule.name.clone(),
            patterns: rule.patterns.clone(),
            actions: rule.actions.clone(),
        }
    }

    pub(super) fn check(&self) -> Result<(), FormError> {
        if self.name.trim().is_empty() {
            return Err(FormError::new(
                FormField::Name,
                "Ponle un nombre a la regla.",
            ));
        }
        if self.patterns.is_empty() {
            return Err(FormError::new(
                FormField::Patterns,
                "Añade al menos un patrón, p. ej. docker-compose*.yml.",
            ));
        }
        if self.actions.is_empty() {
            return Err(FormError::new(
                FormField::Actions,
                "Añade al menos una acción.",
            ));
        }
        for (index, action) in self.actions.iter().enumerate() {
            let missing = if action.label.trim().is_empty() {
                "la etiqueta"
            } else if action.command.trim().is_empty() {
                "el comando"
            } else {
                continue;
            };
            return Err(FormError::new(
                FormField::Actions,
                format!("Acción {}: falta {missing}.", index + 1),
            ));
        }
        Ok(())
    }
}

/// Campo de un formulario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormField {
    Name,
    Command,
    Patterns,
    Actions,
}

/// Por qué no vale un formulario; `field` es `None` si falla el conjunto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FormError {
    pub(crate) field: Option<FormField>,
    pub(crate) message: String,
}

impl FormError {
    fn new(field: FormField, message: impl Into<String>) -> Self {
        Self {
            field: Some(field),
            message: message.into(),
        }
    }
}

impl From<String> for FormError {
    fn from(message: String) -> Self {
        Self {
            field: None,
            message,
        }
    }
}

/// `"a, b ,, c"` → `["a", "b", "c"]`.
pub(crate) fn parse_patterns(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_split_and_trimmed() {
        assert_eq!(
            parse_patterns("docker-compose*.yml,  compose.yaml ,,"),
            vec!["docker-compose*.yml", "compose.yaml"]
        );
    }

    #[test]
    fn errors_point_to_the_field() {
        let mut form = RuleForm::default();
        let field = |form: &RuleForm| form.check().expect_err("incompleta").field;
        assert_eq!(field(&form), Some(FormField::Name));
        form.name = "Compose".into();
        assert_eq!(field(&form), Some(FormField::Patterns));
        form.patterns = vec!["*.yml".into()];
        assert_eq!(field(&form), Some(FormField::Actions));
        form.actions = vec![FileAction {
            label: "Levantar".into(),
            command: " ".into(),
            cwd: axf_config::ActionCwd::Root,
            default: true,
        }];
        let error = form.check().expect_err("sin comando");
        assert_eq!(error.message, "Acción 1: falta el comando.");
        form.actions[0].command = "docker compose up".into();
        assert_eq!(form.check(), Ok(()));
    }
}
