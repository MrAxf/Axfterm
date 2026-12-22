//! Borrador de `[files]`: opciones del explorador y reglas de apertura.

use axf_config::FileRule;

use super::form::{FormError, RuleForm};
use super::{SettingsDraft, slugify};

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

    /// Añade patrones de exclusión; los repetidos se ignoran.
    pub(crate) fn add_files_exclude(&mut self, patterns: Vec<String>) {
        self.edit(|config| {
            for pattern in patterns {
                if !config.files.exclude.contains(&pattern) {
                    config.files.exclude.push(pattern);
                }
            }
        });
    }

    pub(crate) fn remove_files_exclude(&mut self, index: usize) {
        if index < self.config().files.exclude.len() {
            self.edit(|config| {
                config.files.exclude.remove(index);
            });
        }
    }

    /// Regla propia por id.
    pub(crate) fn rule(&self, id: &str) -> Option<&FileRule> {
        self.config().files.rules.iter().find(|rule| rule.id == id)
    }

    /// Crea (`original = None`) o actualiza una regla. Devuelve su id. Una
    /// nueva va primera: es la más concreta y gana la primera que coincide.
    pub(crate) fn save_rule(
        &mut self,
        original: Option<&str>,
        form: &RuleForm,
    ) -> Result<String, FormError> {
        form.check()?;
        let name = form.name.trim().to_owned();
        let mut actions = form.actions.clone();
        let mut default_seen = false;
        for action in &mut actions {
            action.label = action.label.trim().to_owned();
            action.command = action.command.trim().to_owned();
            action.default = action.default && !std::mem::replace(&mut default_seen, true);
        }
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
                rule.patterns = form.patterns.clone();
                rule.actions = actions;
                id.to_owned()
            }
            None => {
                let id = unique_rule_id(&candidate.files.rules, &slugify(&name));
                candidate.files.rules.insert(
                    0,
                    FileRule {
                        id: id.clone(),
                        name,
                        patterns: form.patterns.clone(),
                        actions,
                    },
                );
                id
            }
        };
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(id)
    }

    /// Copia una regla: una propia, justo debajo; una integrada, al final de
    /// las propias.
    pub(crate) fn copy_rule(&mut self, rule: &FileRule, suffix: &str) -> Result<String, String> {
        let mut copy = rule.clone();
        copy.name = format!("{}{suffix}", rule.name);
        copy.id = unique_rule_id(&self.config().files.rules, &slugify(&copy.name));
        let id = copy.id.clone();
        let mut candidate = self.config().clone();
        let rules = &mut candidate.files.rules;
        let index = rules
            .iter()
            .position(|own| own.id == rule.id)
            .map_or(rules.len(), |index| index + 1);
        rules.insert(index, copy);
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(id)
    }

    pub(crate) fn delete_rule(&mut self, id: &str) {
        self.edit(|config| config.files.rules.retain(|rule| rule.id != id));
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
    use super::super::changes::ListKind;
    use super::*;
    use axf_config::{ActionCwd, Config, FileAction};

    fn draft() -> SettingsDraft {
        SettingsDraft::new(Config::default(), None)
    }

    fn action(label: &str, default: bool) -> FileAction {
        FileAction {
            label: label.into(),
            command: "docker compose -f {path} up -d".into(),
            cwd: ActionCwd::FileDir,
            default,
        }
    }

    fn form(name: &str) -> RuleForm {
        RuleForm {
            name: name.into(),
            patterns: vec!["docker-compose.prod.yml".into()],
            actions: vec![action("Levantar", true)],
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
        assert_eq!(draft.config().files.rules[0].id, second, "la nueva, arriba");

        let mut edited = form("Compose producción");
        edited.actions = vec![action("Parar", false)];
        draft.save_rule(Some(&first), &edited).expect("edita");
        let rule = draft.rule(&first).expect("sigue");
        assert_eq!(rule.name, "Compose producción");
        assert_eq!(rule.actions[0].label, "Parar");

        draft.move_item(ListKind::Rules, &second, 1);
        assert_eq!(draft.config().files.rules[1].id, second);
        draft.delete_rule(&second);
        assert_eq!(draft.config().files.rules.len(), 1);
    }

    #[test]
    fn invalid_forms_do_not_touch_the_draft() {
        let mut draft = draft();
        let mut bad = form("Mala");
        bad.patterns.clear();
        assert!(draft.save_rule(None, &bad).is_err());
        let mut bad = form("Mala");
        bad.actions[0].label = "  ".into();
        assert!(draft.save_rule(None, &bad).is_err());
        assert!(!draft.is_dirty());
    }

    #[test]
    fn only_one_action_is_the_default() {
        let mut draft = draft();
        let mut two = form("Dos");
        two.actions.push(action("Parar", true));
        let id = draft.save_rule(None, &two).expect("crea");
        let rule = draft.rule(&id).expect("existe");
        assert!(rule.actions[0].default && !rule.actions[1].default);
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
    fn excluded_patterns_are_added_once_and_removed() {
        let mut draft = draft();
        draft.add_files_exclude(vec!["*.log".into(), "tmp".into(), "*.log".into()]);
        assert_eq!(draft.config().files.exclude, vec!["*.log", "tmp"]);
        draft.remove_files_exclude(0);
        draft.remove_files_exclude(7);
        assert_eq!(draft.config().files.exclude, vec!["tmp"]);
    }
}
