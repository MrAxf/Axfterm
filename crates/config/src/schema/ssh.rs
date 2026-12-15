//! `[ssh]`: el `ssh` del sistema que lanzan los perfiles SSH y los hosts de
//! `~/.ssh/config` que no se ofrecen al importar.
//!
//! ```toml
//! [ssh]
//! binary = "ssh"
//! exclude = ["github.com", "gitlab.com", "bitbucket.org", "ssh.dev.azure.com"]
//! ```
//!
//! Axfterm no abre conexiones: lanza el `ssh` del sistema. Los perfiles SSH
//! se guardan en `[[profiles]]` con su tabla `[profiles.ssh]`.

use serde::{Deserialize, Serialize};

/// Tope de caracteres de `ssh.binary`.
pub const MAX_SSH_BINARY_CHARS: usize = 256;
/// Máximo de entradas de `ssh.exclude`.
pub const MAX_SSH_EXCLUDES: usize = 64;
/// Tope de caracteres de cada entrada de `ssh.exclude`.
pub const MAX_SSH_HOST_CHARS: usize = 255;

/// Hosts que suelen existir en `~/.ssh/config` solo para git.
const DEFAULT_EXCLUDES: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "ssh.dev.azure.com",
];

/// `[ssh]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SshConfig {
    /// Ejecutable de OpenSSH: `ssh` del `PATH` o una ruta.
    pub binary: String,
    /// Hosts de `~/.ssh/config` que no se ofrecen al importar (sin
    /// distinguir mayúsculas).
    pub exclude: Vec<String>,
    /// `discover` de una versión anterior (hosts de `~/.ssh/config` como
    /// perfiles en memoria): se acepta para no invalidar archivos ya
    /// escritos, no tiene efecto y se borra al reescribir `[ssh]`.
    #[serde(rename = "discover", skip_serializing)]
    pub(crate) legacy_discover: LegacyFlag,
}

/// Valor booleano obsoleto que se lee y se descarta. Dos valores siempre son
/// iguales, así que no afecta a comparaciones ni a la escritura.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct LegacyFlag;

impl<'de> Deserialize<'de> for LegacyFlag {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bool::deserialize(deserializer).map(|_| Self)
    }
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            binary: "ssh".to_owned(),
            exclude: DEFAULT_EXCLUDES
                .iter()
                .map(|host| (*host).to_owned())
                .collect(),
            legacy_discover: LegacyFlag,
        }
    }
}

impl SshConfig {
    /// `true` si `host` está excluido.
    pub fn is_excluded(&self, host: &str) -> bool {
        self.exclude
            .iter()
            .any(|excluded| excluded.trim().eq_ignore_ascii_case(host))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_discover_is_accepted_and_ignored() {
        let config: SshConfig =
            toml::from_str("discover = false\nbinary = \"ssh\"\n").expect("válido");
        assert_eq!(config, SshConfig::default());
        assert!(toml::from_str::<SshConfig>("discover = \"x\"\n").is_err());
    }

    #[test]
    fn exclusion_ignores_case() {
        let config = SshConfig::default();
        assert!(config.is_excluded("GitHub.com"));
        assert!(!config.is_excluded("prod"));
    }
}
