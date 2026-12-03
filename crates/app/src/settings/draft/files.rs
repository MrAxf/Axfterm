//! Borrador de `[files]`: opciones del explorador y reglas de apertura.

use axf_config::FileRule;

use super::{SettingsDraft, slugify};
use crate::settings::rule_form::{RuleForm, parse_actions, parse_patterns};

impl SettingsDraft {
    pub(crate) fn set_files_show_hidden(&mut self, show: bool) {
        self.edit(|config| config.files.show_hidden = show);
    }

    pub(crate) fn set_files_respect_gitignore(&mut self, respect: bool) {
        self.edit(|config| config.files.respect_gitignore = respect);
    }

    pub(crate) fn set_files_builtin_rules(&mut self, enabled: bool) {
        self.edit(|config| config.files.builtin_rules = enabled);
    }

    /// Patrones de exclusión separados por comas.
    pub(crate) fn set_files_exclude(&mut self, text: &str) {
        let patterns = parse_patterns(text);
        if patterns != self.config().files.exclude {
            self.edit(|config| config.files.exclude = patterns);
        }
    }

    /// Crea (`original = None`) o actualiza una regla. Devuelve su id.
    pub(crate) fn save_rule(
        &mut self,
        original: Option<&str>,
        form: &RuleForm,
    ) -> Result<String, String> {
        let name = form.name.trim().to_owned();
        if name.is_empty() {
            return Err("Ponle un nombre a la regla.".into());
        }
        let patterns = parse_patterns(&form.patterns);
        if patterns.is_empty() {
            return Err("Indica al menos un patrón, p. ej. docker-compose*.yml.".into());
        }
        let actions = parse_actions(&form.actions)?;
        let mut candidate = self.config().clone();
        let id = match original {
            Some(id) => {
                let rule = candidate
                    .files
                    .rules
                    .iter_mut()
                    .find(|rule| rule.id == id)
                    .ok_or_else(|| format!("La regla «{id}» ya no existe."))?;
                rule.name = name;
                rule.patterns = patterns;
                rule.actions = actions;
                id.to_owned()
            }
            None => {
                let id = unique_rule_id(&candidate.files.rules, &slugify(&name));
                candidate.files.rules.push(FileRule {
                    id: id.clone(),
                    name,
                    patterns,
                    actions,
                });
                id
            }
        };
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(id)
    }

    /// Copia una regla (propia o integrada) al final de las reglas propias.
    pub(crate) fn copy_rule(&mut self, rule: &FileRule, suffix: &str) -> Result<String, String> {
        let mut copy = rule.clone();
        copy.name = format!("{}{suffix}", rule.name);
        copy.id = unique_rule_id(&self.config().files.rules, &slugify(&copy.name));
        let mut candidate = self.config().clone();
        candidate.files.rules.push(copy.clone());
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(copy.id)
    }

    pub(crate) fn delete_rule(&mut self, id: &str) {
        self.edit(|config| config.files.rules.retain(|rule| rule.id != id));
    }

    /// Mueve una regla arriba (`-1`) o abajo (`1`): el orden es la prioridad.
    pub(crate) fn move_rule(&mut self, id: &str, delta: isize) {
        let rules = &self.config().files.rules;
        let Some(index) = rules.iter().position(|rule| rule.id == id) else {
            return;
        };
        let target = index as isize + delta;
        if target < 0 || target >= rules.len() as isize {
            return;
        }
        self.edit(|config| config.files.rules.swap(index, target as usize));
    }
}

fn unique_rule_id(rules: &[FileRule], base: &str) -> String {
    let base = if base.is_empty() { "regla" } else { base };
    let taken = |id: &str| rules.iter().any(|rule| rule.id == id);
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_else(|| base.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_config::Config;

    fn draft() -> SettingsDraft {
        SettingsDraft::new(Config::default(), None)
    }

    fn form(name: &str) -> RuleForm {
        RuleForm {
            name: name.into(),
            patterns: "docker-compose.prod.yml".into(),
            actions: "* Levantar | docker compose -f {path} up -d".into(),
        }
    }

    #[test]
    fn rules_are_created_edited_moved_and_deleted() {
        let mut draft = draft();
        let first = draft.save_rule(None, &form("Compose prod")).expect("crea");
        assert_eq!(first, "compose-prod");
        let second = draft
            .save_rule(None, &form("Compose prod"))
            .expect("crea otra");
        assert_eq!(second, "compose-prod-2");
        assert!(draft.is_dirty());

        let mut edited = form("Compose producción");
        edited.actions = "Parar | docker compose -f {path} down".into();
        draft.save_rule(Some(&first), &edited).expect("edita");
        let rule = &draft.config().files.rules[0];
        assert_eq!(rule.name, "Compose producción");
        assert_eq!(rule.actions[0].label, "Parar");

        draft.move_rule(&second, -1);
        assert_eq!(draft.config().files.rules[0].id, second);
        draft.delete_rule(&second);
        assert_eq!(draft.config().files.rules.len(), 1);
    }

    #[test]
    fn invalid_forms_do_not_touch_the_draft() {
        let mut draft = draft();
        let mut bad = form("Mala");
        bad.patterns = " , ".into();
        assert!(draft.save_rule(None, &bad).is_err());
        let mut bad = form("Mala");
        bad.actions = "sin separador".into();
        assert!(draft.save_rule(None, &bad).is_err());
        assert!(!draft.is_dirty());
    }

    #[test]
    fn builtin_rules_can_be_copied_to_customize() {
        let mut draft = draft();
        let builtin = axf_files::builtin_rules();
        let id = draft
            .copy_rule(&builtin[0], " (personalizada)")
            .expect("copia");
        assert_eq!(draft.config().files.rules[0].id, id);
        assert_eq!(draft.config().files.rules[0].actions, builtin[0].actions);
    }

    #[test]
    fn exclude_is_parsed_from_commas() {
        let mut draft = draft();
        draft.set_files_exclude("*.log, node_modules");
        assert_eq!(draft.config().files.exclude, vec!["*.log", "node_modules"]);
    }
}
