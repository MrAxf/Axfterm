//! `[keymap]`: atajos por acción, como texto crudo.
//!
//! ```toml
//! [keymap]
//! "tab.new" = "ctrl-shift-t"
//! "pane.split-right" = ["ctrl-shift-d", "ctrl-alt-right"]
//! unbind = ["app.quit"]
//! ```
//!
//! Este crate solo comprueba la forma. Qué acciones existen y qué teclas son
//! válidas o reservadas lo valida la app contra su registro de acciones.

use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Máximo de acciones con atajos propios.
pub const MAX_KEYMAP_ENTRIES: usize = 512;

/// `[keymap]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapConfig {
    /// Acciones cuyos atajos por defecto se quitan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unbind: Vec<String>,
    /// `acción -> atajos`, en el orden de la clave.
    #[serde(flatten)]
    pub bindings: BTreeMap<String, KeyChords>,
}

impl KeymapConfig {
    /// Atajos declarados para una acción.
    pub fn chords(&self, action: &str) -> Option<&[String]> {
        self.bindings.get(action).map(|chords| chords.0.as_slice())
    }
}

/// Uno o varios atajos (`"ctrl-t"` o `["ctrl-t", "ctrl-alt-t"]`). Una lista
/// vacía deja la acción sin atajos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyChords(pub Vec<String>);

impl Serialize for KeyChords {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [single] => serializer.serialize_str(single),
            many => many.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for KeyChords {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ChordsVisitor;

        impl<'de> Visitor<'de> for ChordsVisitor {
            type Value = KeyChords;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("un atajo (\"ctrl-shift-t\") o una lista de atajos")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<KeyChords, E> {
                Ok(KeyChords(vec![value.to_owned()]))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<KeyChords, A::Error> {
                let mut chords = Vec::new();
                while let Some(chord) = seq.next_element::<String>()? {
                    chords.push(chord);
                }
                Ok(KeyChords(chords))
            }
        }

        deserializer.deserialize_any(ChordsVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_strings_arrays_and_unbind() {
        let keymap: KeymapConfig = toml::from_str(
            r#"
"tab.new" = "ctrl-shift-t"
"pane.split" = ["ctrl-shift-d", "ctrl-k ctrl-right"]
"palette.open" = []
unbind = ["app.quit"]
"#,
        )
        .expect("keymap válido");
        assert_eq!(keymap.unbind, vec!["app.quit"]);
        assert_eq!(
            keymap.chords("tab.new"),
            Some(&["ctrl-shift-t".to_owned()][..])
        );
        assert_eq!(keymap.chords("pane.split").map(<[String]>::len), Some(2));
        assert_eq!(keymap.chords("palette.open"), Some(&[][..]));
        assert!(!keymap.bindings.contains_key("unbind"));
    }

    #[test]
    fn rejects_other_value_types() {
        assert!(toml::from_str::<KeymapConfig>("\"tab.new\" = 3\n").is_err());
        assert!(toml::from_str::<KeymapConfig>("\"tab.new\" = [1]\n").is_err());
    }

    #[test]
    fn serializes_single_chords_as_strings() {
        let mut keymap = KeymapConfig::default();
        keymap
            .bindings
            .insert("tab.new".into(), KeyChords(vec!["ctrl-t".into()]));
        keymap.bindings.insert(
            "tab.close".into(),
            KeyChords(vec!["ctrl-w".into(), "ctrl-f4".into()]),
        );
        let text = toml::to_string(&keymap).expect("serializa");
        assert!(text.contains("\"tab.new\" = \"ctrl-t\""));
        assert!(text.contains("\"tab.close\" = [\"ctrl-w\", \"ctrl-f4\"]"));
    }
}
