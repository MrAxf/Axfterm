//! Atajos efectivos: defaults del registro de acciones + `[keymap]`.
//!
//! - `"<accion>" = "ctrl-shift-t"` o una lista sustituye los atajos por
//!   defecto de esa acción (una lista vacía la deja sin atajo).
//! - `unbind = [...]` acepta ids de acción o atajos concretos.
//!
//! Un atajo de app debe llevar Ctrl, Alt o la tecla de plataforma (o ser una
//! tecla de función): nunca se roba en silencio una tecla de la terminal.

use std::collections::BTreeMap;

use axf_config::KeymapConfig;
use std::rc::Rc;

use axf_ui::gpui::{
    App, Global, KeyBinding, KeyBindingContextPredicate, Keystroke, OperatingSystem,
};

use crate::actions::{self, ActionSpec, REGISTRY, WORKSPACE_CONTEXT};

/// Atajos resueltos y avisos para el usuario.
#[derive(Debug, Default)]
pub(crate) struct Keymap {
    /// `(acción, atajo)` en orden del registro.
    bindings: Vec<(&'static ActionSpec, String)>,
    /// Problemas encontrados en `[keymap]`; se muestran como aviso.
    pub(crate) errors: Vec<String>,
}

impl Keymap {
    /// Resuelve los atajos de la plataforma actual.
    pub(crate) fn resolve(config: &KeymapConfig) -> Self {
        let mut errors = Vec::new();
        for id in config.bindings.keys() {
            if actions::find(id).is_none() {
                errors.push(format!("[keymap]: la acción «{id}» no existe"));
            }
        }

        let mut bindings = Vec::new();
        for spec in REGISTRY.iter().filter(|spec| spec.available()) {
            let chords: Vec<String> = match config.chords(spec.id) {
                Some(custom) => custom.to_vec(),
                None => spec.keys.iter().map(|key| (*key).to_owned()).collect(),
            };
            if config.unbind.iter().any(|entry| entry == spec.id) {
                continue;
            }
            for chord in chords {
                let chord = chord.trim().to_ascii_lowercase();
                if config
                    .unbind
                    .iter()
                    .any(|entry| entry.eq_ignore_ascii_case(&chord))
                {
                    continue;
                }
                match validate_chord(&chord) {
                    Ok(()) => bindings.push((spec, chord)),
                    Err(reason) => errors.push(format!("[keymap] {}: «{chord}» {reason}", spec.id)),
                }
            }
        }

        let mut seen: BTreeMap<String, &'static str> = BTreeMap::new();
        bindings.retain(|(spec, chord)| match seen.get(chord) {
            Some(owner) => {
                errors.push(format!(
                    "[keymap]: «{chord}» ya está asignado a {owner}; se ignora en {}",
                    spec.id
                ));
                false
            }
            None => {
                seen.insert(chord.clone(), spec.id);
                true
            }
        });
        Self { bindings, errors }
    }

    /// Instala los atajos en GPUI (reemplaza los de la app anteriores).
    ///
    /// Conserva los atajos que registró `gpui-kit` en su `init` (Enter,
    /// Backspace, flechas… de los campos de texto, diálogos y menús): la
    /// primera llamada los guarda antes de limpiar y cada instalación los
    /// repone, porque `clear_key_bindings` borra todo el keymap.
    pub(crate) fn install(&self, cx: &mut App) {
        if !cx.has_global::<BaseBindings>() {
            let base = cx.key_bindings().borrow().bindings().cloned().collect();
            cx.set_global(BaseBindings(base));
        }
        let base = cx.global::<BaseBindings>().0.clone();
        cx.clear_key_bindings();
        cx.bind_keys(base);
        let context = KeyBindingContextPredicate::parse(WORKSPACE_CONTEXT)
            .ok()
            .map(Rc::new);
        let mut list: Vec<KeyBinding> = self
            .bindings
            .iter()
            .filter_map(|(spec, chord)| {
                KeyBinding::load(chord, (spec.build)(), context.clone(), false, None, cx).ok()
            })
            .collect();
        list.extend(crate::internal_bindings());
        cx.bind_keys(list);
    }

    /// Atajos efectivos de una acción, en sintaxis GPUI.
    pub(crate) fn chords_for(&self, id: &str) -> Vec<&str> {
        self.bindings
            .iter()
            .filter(|(spec, _)| spec.id == id)
            .map(|(_, chord)| chord.as_str())
            .collect()
    }

    /// Acción que tiene asignado un atajo, si alguna.
    pub(crate) fn owner_of(&self, chord: &str) -> Option<&'static ActionSpec> {
        self.bindings
            .iter()
            .find(|(_, existing)| existing == chord)
            .map(|(spec, _)| *spec)
    }

    /// Atajos de una acción, formateados para mostrar (`Ctrl+Shift+T`).
    pub(crate) fn display_for(&self, id: &str) -> Option<String> {
        let chords: Vec<String> = self
            .bindings
            .iter()
            .filter(|(spec, _)| spec.id == id)
            .map(|(_, chord)| format_chord(chord))
            .collect();
        (!chords.is_empty()).then(|| chords.join(" · "))
    }
}

/// Keymap activo, para mostrar atajos en la paleta y la sidebar.
#[derive(Debug, Default)]
pub(crate) struct ActiveKeymap(pub(crate) Keymap);

impl Global for ActiveKeymap {}

/// Atajos de los componentes de `gpui-kit`, capturados antes de la primera
/// instalación del keymap de la app.
struct BaseBindings(Vec<KeyBinding>);

impl Global for BaseBindings {}

/// Valida un atajo (posible secuencia separada por espacios).
pub(crate) fn validate_chord(chord: &str) -> Result<(), &'static str> {
    if chord.is_empty() {
        return Err("está vacío");
    }
    let mut parts = chord.split_whitespace();
    let first = parts.next().ok_or("está vacío")?;
    for part in std::iter::once(first).chain(parts) {
        let keystroke =
            Keystroke::parse_with_os(part, host_os()).map_err(|_| "no es un atajo válido")?;
        let modifiers = keystroke.modifiers;
        let function_key = keystroke.key.len() > 1
            && keystroke.key.starts_with('f')
            && keystroke.key[1..].chars().all(|ch| ch.is_ascii_digit());
        if !(modifiers.control || modifiers.alt || modifiers.platform || function_key) {
            return Err("necesita Ctrl, Alt o una tecla de función");
        }
        if matches!(part, "ctrl-c" | "ctrl-d" | "ctrl-z") {
            return Err("pertenece a la terminal");
        }
    }
    Ok(())
}

/// Sistema operativo para resolver alias de GPUI (`secondary-`).
pub(crate) fn host_os() -> OperatingSystem {
    if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(windows) {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    }
}

/// `ctrl-shift-t` → `Ctrl+Shift+T`.
pub(crate) fn format_chord(chord: &str) -> String {
    chord
        .split_whitespace()
        .map(|step| {
            step.split('-')
                .map(|part| match part {
                    "ctrl" => "Ctrl".to_owned(),
                    "shift" => "Shift".to_owned(),
                    "alt" => "Alt".to_owned(),
                    "cmd" | "super" | "win" => "Win".to_owned(),
                    "pageup" => "RePág".to_owned(),
                    "pagedown" => "AvPág".to_owned(),
                    "left" => "←".to_owned(),
                    "right" => "→".to_owned(),
                    "up" => "↑".to_owned(),
                    "down" => "↓".to_owned(),
                    "tab" => "Tab".to_owned(),
                    other => {
                        let mut chars = other.chars();
                        match chars.next() {
                            Some(first) => first.to_uppercase().chain(chars).collect(),
                            None => String::new(),
                        }
                    }
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_config::KeyChords;

    fn config(bindings: &[(&str, &[&str])], unbind: &[&str]) -> KeymapConfig {
        KeymapConfig {
            unbind: unbind.iter().map(|s| (*s).to_owned()).collect(),
            bindings: bindings
                .iter()
                .map(|(id, keys)| {
                    (
                        (*id).to_owned(),
                        KeyChords(keys.iter().map(|k| (*k).to_owned()).collect()),
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn defaults_resolve_without_errors() {
        let keymap = Keymap::resolve(&KeymapConfig::default());
        assert!(keymap.errors.is_empty(), "{:?}", keymap.errors);
        assert_eq!(
            keymap.display_for("tab.new").as_deref(),
            Some("Ctrl+Shift+T")
        );
    }

    #[test]
    fn override_replaces_defaults() {
        let keymap = Keymap::resolve(&config(&[("tab.new", &["ctrl-alt-n"])], &[]));
        assert_eq!(keymap.display_for("tab.new").as_deref(), Some("Ctrl+Alt+N"));
    }

    #[test]
    fn unbind_by_action_and_by_chord() {
        let keymap = Keymap::resolve(&config(&[], &["app.quit", "ctrl-pageup"]));
        assert!(keymap.display_for("app.quit").is_none());
        assert_eq!(
            keymap.display_for("tab.previous").as_deref(),
            Some("Ctrl+Shift+Tab")
        );
    }

    #[test]
    fn terminal_keys_are_rejected() {
        let keymap = Keymap::resolve(&config(&[("tab.new", &["ctrl-c", "a", "tab"])], &[]));
        assert_eq!(keymap.errors.len(), 3, "{:?}", keymap.errors);
        assert!(keymap.display_for("tab.new").is_none());
    }

    #[test]
    fn unknown_action_and_conflicts_are_reported() {
        let keymap = Keymap::resolve(&config(
            &[("nope", &["ctrl-alt-q"]), ("tab.close", &["ctrl-shift-t"])],
            &[],
        ));
        assert_eq!(keymap.errors.len(), 2, "{:?}", keymap.errors);
    }

    #[test]
    fn function_keys_are_allowed() {
        assert!(validate_chord("f11").is_ok());
        assert!(validate_chord("shift-x").is_err());
    }
}
