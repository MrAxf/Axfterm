//! Ámbito de la instancia única: un proceso por directorio de estado efectivo.
//!
//! Producción conserva los nombres históricos para no romper actualizaciones
//! ni el reenvío desde Explorer. Cualquier otro directorio (dev, Studio,
//! `AXFTERM_CONFIG_DIR`) recibe un hash estable de su ruta. Dos binarios que
//! apuntan al mismo directorio comparten instancia para no escribir la misma
//! sesión, historial o config a la vez.

use std::path::Path;

use axf_config::{Channel, channel, config_dir, default_config_dir};

const MUTEX_PREFIX: &str = "Local\\Axfterm.SingleInstance";
const PIPE_PREFIX: &str = r"\\.\pipe\axfterm-single-instance";

/// Nombres del mutex y del pipe para esta instancia.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Names {
    pub(super) mutex: String,
    pub(super) pipe: String,
}

impl Names {
    fn legacy() -> Self {
        Self {
            mutex: MUTEX_PREFIX.to_owned(),
            pipe: PIPE_PREFIX.to_owned(),
        }
    }

    fn with_suffix(suffix: &str) -> Self {
        Self {
            mutex: format!("{MUTEX_PREFIX}.{suffix}"),
            pipe: format!("{PIPE_PREFIX}-{suffix}"),
        }
    }
}

/// Nombres correspondientes al directorio de estado de este proceso.
pub(super) fn names() -> Names {
    match (config_dir(), default_config_dir(Channel::Stable)) {
        (Ok(effective), Ok(stable)) => names_for(&effective, &stable),
        // Sin directorio resoluble la app arranca con defaults en memoria; el
        // canal sigue separando dev de producción.
        _ => names_for_channel(channel()),
    }
}

fn names_for_channel(channel: Channel) -> Names {
    match channel {
        Channel::Stable => Names::legacy(),
        Channel::Dev => Names::with_suffix("dev"),
    }
}

fn names_for(effective: &Path, stable: &Path) -> Names {
    let key = path_key(effective);
    if key == path_key(stable) {
        Names::legacy()
    } else {
        Names::with_suffix(&format!("dir-{:016x}", hash(&key)))
    }
}

/// Clave estable para comparar rutas incluso antes de que existan.
fn path_key(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut text = canonical.to_string_lossy().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{rest}");
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_owned();
    }
    text = text.to_ascii_lowercase();
    while text.len() > 1 && text.ends_with('\\') && !text.ends_with(":\\") {
        text.pop();
    }
    text
}

/// FNV-1a de 64 bits: corto, sin dependencias y estable entre ejecuciones.
fn hash(text: &str) -> u64 {
    let mut value = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        value ^= u64::from(*byte);
        value = value.wrapping_mul(0x0000_0100_0000_01b3);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const STABLE: &str = r"C:\Users\ana\AppData\Roaming\axfterm";
    const DEV: &str = r"C:\Users\ana\AppData\Roaming\axfterm-dev";

    #[test]
    fn stable_default_uses_legacy_names() {
        let names = names_for(Path::new(STABLE), Path::new(STABLE));
        assert_eq!(names.mutex, "Local\\Axfterm.SingleInstance");
        assert_eq!(names.pipe, r"\\.\pipe\axfterm-single-instance");
    }

    #[test]
    fn dev_default_has_its_own_names() {
        let names = names_for(Path::new(DEV), Path::new(STABLE));
        assert_ne!(names.mutex, "Local\\Axfterm.SingleInstance");
        assert_ne!(names.pipe, r"\\.\pipe\axfterm-single-instance");
        assert!(
            names
                .mutex
                .starts_with("Local\\Axfterm.SingleInstance.dir-")
        );
        assert!(
            names
                .pipe
                .starts_with(r"\\.\pipe\axfterm-single-instance-dir-")
        );
    }

    #[test]
    fn an_explicit_directory_gets_a_stable_hash() {
        let first = names_for(Path::new(r"C:\repo\target\studio\home"), Path::new(STABLE));
        let again = names_for(Path::new(r"c:\REPO\target\studio\home\"), Path::new(STABLE));
        let other = names_for(Path::new(r"C:\repo\target\otro\home"), Path::new(STABLE));
        assert_eq!(first, again);
        assert_ne!(first, other);
        assert!(
            first
                .mutex
                .starts_with("Local\\Axfterm.SingleInstance.dir-")
        );
        assert!(
            first
                .pipe
                .starts_with(r"\\.\pipe\axfterm-single-instance-dir-")
        );
    }

    #[test]
    fn channel_fallback_matches_the_build() {
        assert_eq!(names_for_channel(Channel::Stable), Names::legacy());
        assert_eq!(names_for_channel(Channel::Dev), Names::with_suffix("dev"));
    }

    #[test]
    fn hash_is_deterministic() {
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(hash("a"), hash("b"));
    }
}
