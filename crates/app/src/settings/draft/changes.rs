//! Lista de cambios sin guardar («antes → ahora») y cómo deshacer cada uno.
//!
//! Compara el borrador con la config del archivo: los ajustes de la tabla
//! [`SETTINGS`], los perfiles, las reglas propias y los atajos. Lo que no
//! encaja en nada de eso (al restaurar los valores por defecto) sale como un
//! único cambio, para que la lista nunca calle una diferencia.

use axf_config::{Config, FileRule, Profile, ProfileId};

use super::{SettingsDraft, SettingsSection};
use crate::actions::REGISTRY;
use crate::keymap::{Keymap, format_chord};
use crate::settings::catalog::{SETTINGS, Setting};

/// Elemento del panel al que se puede ir (y que se resalta al llegar).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// Fila de un ajuste, por clave.
    Setting(&'static str),
    /// Perfil, por id.
    Profile(String),
    /// Regla propia, por id.
    Rule(String),
    /// Regla integrada, por id.
    Builtin(String),
    /// Acción de los atajos.
    Shortcut(&'static str),
}

/// Lista ordenable de la config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListKind {
    Profiles,
    Rules,
}

/// Qué deshacer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Undo {
    Setting(&'static str),
    DefaultProfile,
    /// Quita lo añadido, repone lo borrado o vuelve a la versión guardada.
    Item(ListKind, String),
    Order(ListKind),
    Shortcut(&'static str),
    /// Entradas de `[keymap]` que no cambian el atajo de ninguna acción.
    Keymap,
    /// Opciones que el panel no enseña.
    Rest,
}

/// Un cambio pendiente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) section: SettingsSection,
    /// Grupo dentro de la sección, si aporta algo.
    pub(crate) group: Option<&'static str>,
    pub(crate) label: String,
    pub(crate) from: String,
    pub(crate) to: String,
    /// Dónde está; `None` si ya no se ve (borrado) o no tiene fila.
    pub(crate) target: Option<Target>,
    pub(crate) undo: Undo,
}

/// Lo común de perfiles y reglas.
trait Item: Clone + PartialEq {
    const KIND: ListKind;
    const SECTION: SettingsSection;
    const NOUN: &'static str;
    const ORDER: &'static str;
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn target(&self) -> Target;
    /// Texto de «antes» y «ahora» de una edición.
    fn edited(&self, now: &Self) -> (String, String);
    fn list(config: &Config) -> &Vec<Self>;
    fn list_mut(config: &mut Config) -> &mut Vec<Self>;
}

impl Item for Profile {
    const KIND: ListKind = ListKind::Profiles;
    const SECTION: SettingsSection = SettingsSection::Profiles;
    const NOUN: &'static str = "Perfil";
    const ORDER: &'static str = "Orden de los perfiles";

    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn target(&self) -> Target {
        Target::Profile(self.id.to_string())
    }

    fn edited(&self, now: &Self) -> (String, String) {
        if self.command != now.command {
            (self.command.clone(), now.command.clone())
        } else {
            renamed(&self.name, &now.name)
        }
    }

    fn list(config: &Config) -> &Vec<Self> {
        &config.profiles
    }

    fn list_mut(config: &mut Config) -> &mut Vec<Self> {
        &mut config.profiles
    }
}

impl Item for FileRule {
    const KIND: ListKind = ListKind::Rules;
    const SECTION: SettingsSection = SettingsSection::Files;
    const NOUN: &'static str = "Regla";
    const ORDER: &'static str = "Prioridad de las reglas";

    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn target(&self) -> Target {
        Target::Rule(self.id.clone())
    }

    fn edited(&self, now: &Self) -> (String, String) {
        renamed(&self.name, &now.name)
    }

    fn list(config: &Config) -> &Vec<Self> {
        &config.files.rules
    }

    fn list_mut(config: &mut Config) -> &mut Vec<Self> {
        &mut config.files.rules
    }
}

fn renamed(was: &str, now: &str) -> (String, String) {
    let now = if was == now { "Editado" } else { now };
    (was.to_owned(), now.to_owned())
}

/// Ids comunes a las dos listas, en el orden de la primera.
fn shared_order<'a, T: Item>(list: &'a [T], other: &[T]) -> Vec<&'a str> {
    list.iter()
        .map(Item::id)
        .filter(|id| other.iter().any(|item| item.id() == *id))
        .collect()
}

fn item_changes<T: Item>(base: &Config, draft: &Config, out: &mut Vec<Change>) {
    let (old, now) = (T::list(base), T::list(draft));
    let mut push = |label: String, from: String, to: String, target, undo| {
        out.push(Change {
            section: T::SECTION,
            group: None,
            label,
            from,
            to,
            target,
            undo,
        });
    };
    let label = |item: &T| format!("{} «{}»", T::NOUN, item.name());
    for item in now {
        let undo = Undo::Item(T::KIND, item.id().to_owned());
        match old.iter().find(|was| was.id() == item.id()) {
            None => push(
                label(item),
                "—".into(),
                "Añadido".into(),
                Some(item.target()),
                undo,
            ),
            Some(was) if was != item => {
                let (from, to) = was.edited(item);
                push(label(item), from, to, Some(item.target()), undo);
            }
            Some(_) => {}
        }
    }
    for was in old {
        if !now.iter().any(|item| item.id() == was.id()) {
            let undo = Undo::Item(T::KIND, was.id().to_owned());
            push(label(was), was.name().into(), "Borrado".into(), None, undo);
        }
    }
    if shared_order(old, now) != shared_order(now, old) {
        push(
            T::ORDER.into(),
            "Guardado".into(),
            "Cambiado".into(),
            None,
            Undo::Order(T::KIND),
        );
    }
}

/// Deja un elemento como en `base`.
fn restore_item<T: Item>(base: &Config, draft: &mut Config, id: &str) {
    let old = T::list(base);
    let list = T::list_mut(draft);
    let current = list.iter().position(|item| item.id() == id);
    match (old.iter().position(|item| item.id() == id), current) {
        (Some(was), Some(index)) => list[index] = old[was].clone(),
        (Some(was), None) => list.insert(was.min(list.len()), old[was].clone()),
        (None, Some(index)) => {
            list.remove(index);
        }
        (None, None) => {}
    }
}

/// Repone el orden de `base`; lo añadido queda al final.
fn restore_order<T: Item>(base: &Config, draft: &mut Config) {
    let old = T::list(base);
    T::list_mut(draft).sort_by_key(|item| {
        old.iter()
            .position(|was| was.id() == item.id())
            .unwrap_or(usize::MAX)
    });
}

/// Atajos de una acción, para leer.
fn chords_text(keymap: &Keymap, id: &str) -> String {
    let chords: Vec<String> = keymap
        .chords_for(id)
        .into_iter()
        .map(format_chord)
        .collect();
    if chords.is_empty() {
        "Sin atajo".into()
    } else {
        chords.join(", ")
    }
}

fn profile_name(config: &Config, id: &ProfileId) -> String {
    config
        .profile(id)
        .map_or_else(|| id.to_string(), |profile| profile.name.clone())
}

/// Copia de `from` a `to` todo lo que la lista sabe nombrar.
fn copy_known(from: &Config, to: &mut Config) {
    for field in SETTINGS.iter().filter_map(|setting| setting.field) {
        (field.copy)(from, to);
    }
    to.terminal.default_profile = from.terminal.default_profile.clone();
    to.profiles = from.profiles.clone();
    to.files.rules = from.files.rules.clone();
    to.keymap = from.keymap.clone();
}

impl SettingsDraft {
    /// `true` si un ajuste de la tabla tiene un valor sin guardar.
    pub(crate) fn is_changed(&self, setting: &Setting) -> bool {
        setting.differs(&self.base, &self.draft)
    }

    /// Cambios sin guardar, por orden de sección.
    pub(crate) fn changes(&self) -> Vec<Change> {
        if !self.is_dirty() {
            return Vec::new();
        }
        let (base, draft) = (&self.base, &self.draft);
        let mut out: Vec<Change> = SETTINGS
            .iter()
            .filter(|setting| self.is_changed(setting))
            .map(|setting| Change {
                section: setting.section,
                group: setting.group(),
                label: setting.label.into(),
                from: (setting.show)(base),
                to: (setting.show)(draft),
                target: Some(Target::Setting(setting.key)),
                undo: Undo::Setting(setting.key),
            })
            .collect();
        let (was, now) = (
            &base.terminal.default_profile,
            &draft.terminal.default_profile,
        );
        if was != now {
            out.push(Change {
                section: SettingsSection::Profiles,
                group: None,
                label: "Perfil predeterminado".into(),
                from: profile_name(base, was),
                to: profile_name(draft, now),
                target: Some(Target::Profile(now.to_string())),
                undo: Undo::DefaultProfile,
            });
        }
        item_changes::<Profile>(base, draft, &mut out);
        item_changes::<FileRule>(base, draft, &mut out);
        self.shortcut_changes(&mut out);
        let mut probe = base.clone();
        copy_known(draft, &mut probe);
        if probe != *draft {
            out.push(Change {
                section: SettingsSection::Appearance,
                group: None,
                label: "Opciones que solo están en config.toml".into(),
                from: "Guardado".into(),
                to: "Por defecto".into(),
                target: None,
                undo: Undo::Rest,
            });
        }
        // Estable: dentro de una sección se conserva el orden de arriba.
        out.sort_by_key(|change| change.section.index());
        out
    }

    fn shortcut_changes(&self, out: &mut Vec<Change>) {
        if self.base.keymap == self.draft.keymap {
            return;
        }
        let (old, now) = (Keymap::resolve(&self.base.keymap), self.keymap());
        let before = out.len();
        for spec in REGISTRY.iter().filter(|spec| spec.available()) {
            if old.chords_for(spec.id) != now.chords_for(spec.id) {
                out.push(Change {
                    section: SettingsSection::Shortcuts,
                    group: None,
                    label: spec.label.into(),
                    from: chords_text(&old, spec.id),
                    to: chords_text(&now, spec.id),
                    target: Some(Target::Shortcut(spec.id)),
                    undo: Undo::Shortcut(spec.id),
                });
            }
        }
        if out.len() == before {
            out.push(Change {
                section: SettingsSection::Shortcuts,
                group: None,
                label: "Entradas de [keymap] sin efecto".into(),
                from: "Guardado".into(),
                to: "Quitadas".into(),
                target: None,
                undo: Undo::Keymap,
            });
        }
    }

    /// Deshace un cambio de la lista.
    pub(crate) fn undo(&mut self, undo: &Undo) {
        let base = self.base.clone();
        self.edit(|draft| match undo {
            Undo::Setting(key) => {
                if let Some(field) = Setting::find(key).and_then(|setting| setting.field) {
                    (field.copy)(&base, draft);
                }
            }
            Undo::DefaultProfile => {
                let id = &base.terminal.default_profile;
                if draft.profile(id).is_none() {
                    restore_item::<Profile>(&base, draft, id.as_str());
                }
                draft.terminal.default_profile = id.clone();
            }
            Undo::Item(ListKind::Profiles, id) => {
                restore_item::<Profile>(&base, draft, id);
                // Nunca sin perfiles ni con un predeterminado que no existe.
                if draft.profiles.is_empty() {
                    draft.profiles.clone_from(&base.profiles);
                }
                if draft.default_profile().is_none() {
                    draft.terminal.default_profile =
                        if draft.profile(&base.terminal.default_profile).is_some() {
                            base.terminal.default_profile.clone()
                        } else {
                            draft.profiles[0].id.clone()
                        };
                }
            }
            Undo::Item(ListKind::Rules, id) => restore_item::<FileRule>(&base, draft, id),
            Undo::Order(ListKind::Profiles) => restore_order::<Profile>(&base, draft),
            Undo::Order(ListKind::Rules) => restore_order::<FileRule>(&base, draft),
            Undo::Shortcut(id) => {
                let (from, to) = (&base.keymap, &mut draft.keymap);
                match from.bindings.get(*id) {
                    Some(chords) => {
                        to.bindings.insert((*id).to_owned(), chords.clone());
                    }
                    None => {
                        to.bindings.remove(*id);
                    }
                }
                to.unbind.retain(|entry| entry != id);
                if from.unbind.iter().any(|entry| entry == id) {
                    to.unbind.push((*id).to_owned());
                }
            }
            Undo::Keymap => draft.keymap = base.keymap.clone(),
            Undo::Rest => {
                let mut next = base.clone();
                copy_known(draft, &mut next);
                *draft = next;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> SettingsDraft {
        SettingsDraft::new(
            Config::with_profiles(
                vec![
                    Profile::new("pwsh", "PowerShell", "pwsh -NoLogo"),
                    Profile::new("cmd", "CMD", "cmd /Q"),
                    Profile::new("bash", "Bash", "bash -l"),
                ],
                Some(ProfileId::new("pwsh")),
            ),
            None,
        )
    }

    /// Deshacer cada cambio de la lista deja el borrador limpio.
    fn undo_all(draft: &mut SettingsDraft) {
        for change in draft.changes() {
            draft.undo(&change.undo);
        }
        assert!(!draft.is_dirty(), "queda: {:?}", draft.changes());
    }

    #[test]
    fn a_clean_draft_has_no_changes() {
        assert!(draft().changes().is_empty());
    }

    #[test]
    fn settings_say_before_and_after() {
        let mut draft = draft();
        draft.set_scrollback(20_000.0);
        draft.set_ui_font_size(16.0);
        let changes = draft.changes();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].label, "Tamaño");
        assert_eq!(changes[0].group, Some("Texto y escala"));
        assert_eq!(
            (changes[1].from.as_str(), changes[1].to.as_str()),
            ("10.000", "20.000")
        );
        draft.undo(&changes[0].undo);
        assert_eq!(draft.changes().len(), 1);
        undo_all(&mut draft);
    }

    #[test]
    fn profiles_report_added_edited_deleted_and_order() {
        let mut draft = draft();
        draft
            .duplicate_profile(&ProfileId::new("pwsh"))
            .expect("duplica");
        draft.set_default_profile(&ProfileId::new("bash"));
        draft
            .delete_profile(&ProfileId::new("pwsh"))
            .expect("borra");
        draft.move_item(ListKind::Profiles, "bash", 0);
        let changes = draft.changes();
        let has = |to: &str| changes.iter().any(|change| change.to == to);
        assert!(has("Añadido") && has("Borrado") && has("Cambiado"));
        assert!(has("Bash"), "nuevo predeterminado");
        let deleted = changes.iter().find(|change| change.to == "Borrado");
        assert_eq!(deleted.and_then(|change| change.target.clone()), None);
        undo_all(&mut draft);
    }

    #[test]
    fn undoing_never_leaves_a_missing_default_profile() {
        let mut draft = draft();
        let copy = draft
            .duplicate_profile(&ProfileId::new("cmd"))
            .expect("duplica");
        draft.set_default_profile(&copy);
        draft.undo(&Undo::Item(ListKind::Profiles, copy.to_string()));
        assert!(draft.config().default_profile().is_some());
        assert!(!draft.is_dirty());
    }

    #[test]
    fn reassigned_shortcuts_are_two_changes() {
        let mut draft = draft();
        draft.reassign("tab.new", "ctrl-shift-w").expect("reasigna");
        let changes = draft.changes();
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().any(|change| change.to == "Sin atajo"));
        undo_all(&mut draft);
    }

    #[test]
    fn options_without_a_row_are_not_silenced() {
        let mut base = draft().config().clone();
        base.git.refresh_ms = 4_000;
        base.terminal.font_features = vec!["ss01".into()];
        let mut draft = SettingsDraft::new(base, None);
        draft.restore_defaults();
        let changes = draft.changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].undo, Undo::Rest);
        undo_all(&mut draft);
    }
}
