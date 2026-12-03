//! Perfiles de terminal: qué programa arranca una pestaña.
//!
//! El crate no abre PTYs ni conoce GPUI: un [`Profile`] describe un comando
//! que la app tokeniza ([`tokenize`]) y entrega al PTY tal cual, sin shell
//! intermedio ni variables de entorno.

mod discover;
mod tokenize;
mod wsl;

pub use discover::{
    DetectedProfile, Discovery, DiscoveryHost, Platform, SystemHost, discover, discover_with,
};
pub use tokenize::{CommandError, CommandLine, tokenize};
pub use wsl::{parse_wsl_distros, wsl_distro_from, wsl_distros};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

/// Máximo de perfiles declarados.
pub const MAX_PROFILES: usize = 32;
/// Máximo de caracteres de un nombre o id.
pub const MAX_PROFILE_NAME_CHARS: usize = 64;
/// Máximo de caracteres de `command`.
pub const MAX_PROFILE_COMMAND_CHARS: usize = 1024;

/// Identificador estable de perfil (slug: minúsculas, dígitos, `-`, `_`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(String);

impl ProfileId {
    /// Construye un id a partir de su valor textual.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Valor textual.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `true` si está vacío (no declarado).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `true` si el id respeta el formato de slug.
    pub fn is_valid_slug(&self) -> bool {
        is_slug(&self.0)
    }
}

/// `true` si `value` es un slug: empieza por alfanumérico en minúscula y
/// sigue con minúsculas, dígitos, `-` o `_`.
pub(crate) fn is_slug(value: &str) -> bool {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    value.len() <= MAX_PROFILE_NAME_CHARS
        && characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || character == '-'
                || character == '_'
        })
}

/// Convierte un texto libre en slug estable (`Ubuntu 22.04` → `ubuntu-22-04`).
pub(crate) fn slugify(value: &str) -> String {
    let mut slug = String::with_capacity(value.len());
    let mut last_dash = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let mut slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        slug.push_str("perfil");
    }
    if slug.len() > MAX_PROFILE_NAME_CHARS {
        slug.truncate(MAX_PROFILE_NAME_CHARS);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    slug
}

impl fmt::Display for ProfileId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for ProfileId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for ProfileId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// Perfil de terminal (`[[profiles]]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Identificador estable que guardan las pestañas.
    pub id: ProfileId,
    /// Nombre visible (título inicial de la pestaña).
    pub name: String,
    /// Una línea: ejecutable + argumentos.
    pub command: String,
    /// Icono: id de catálogo (`brand/git`, `tabler/terminal-2`) o ruta a una
    /// imagen. Sin icono, la app usa el del ejecutable o uno genérico.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Comando base de cada agente en este perfil (`opencode = "opencode2"`),
    /// por id de agente. Sin entrada, se usa el comando del registro.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_commands: BTreeMap<String, String>,
}

impl Profile {
    /// Crea un perfil sin icono.
    pub fn new(
        id: impl Into<ProfileId>,
        name: impl Into<String>,
        command: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            command: command.into(),
            icon: None,
            agent_commands: BTreeMap::new(),
        }
    }

    /// Fija el icono.
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Comando base del agente `agent` en este perfil, si lo sobrescribe.
    pub fn agent_command(&self, agent: &str) -> Option<&str> {
        self.agent_commands
            .get(agent)
            .map(|command| command.trim())
            .filter(|command| !command.is_empty())
    }

    /// Tokeniza `command` en ejecutable + argv.
    pub fn command_line(&self) -> Result<CommandLine, CommandError> {
        tokenize(&self.command)
    }

    /// Stem del ejecutable (`pwsh`, `bash`), para iconos y diagnósticos.
    pub fn program_stem(&self) -> String {
        self.command_line()
            .map(|line| {
                Path::new(&line.program)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(&line.program)
                    .to_owned()
            })
            .unwrap_or_default()
    }

    /// Distro WSL que arranca este perfil, si es un comando `wsl`.
    pub fn wsl_distro(&self) -> Option<String> {
        let line = self.command_line().ok()?;
        wsl_distro_from(&line.program, &line.args)
    }
}

/// Perfil de respaldo de la plataforma cuando no hay nada mejor.
pub fn fallback_profile() -> Profile {
    if cfg!(windows) {
        Profile::new("cmd", "Símbolo del sistema", "cmd.exe").with_icon("tabler/terminal-2")
    } else {
        Profile::new("sh", "sh", "/bin/sh").with_icon("tabler/terminal-2")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_stable_and_bounded() {
        assert_eq!(slugify("Ubuntu 22.04 LTS"), "ubuntu-22-04-lts");
        assert_eq!(slugify("___"), "perfil");
        assert_eq!(slugify(&"x".repeat(100)).len(), MAX_PROFILE_NAME_CHARS);
        assert!(ProfileId::new("git-bash").is_valid_slug());
        assert!(ProfileId::new("msys2_fish").is_valid_slug());
        assert!(!ProfileId::new("").is_valid_slug());
        assert!(!ProfileId::new("Con espacios").is_valid_slug());
        assert!(!ProfileId::new("Mayus").is_valid_slug());
        assert!(!ProfileId::new("-inicio").is_valid_slug());
    }

    #[test]
    fn profile_helpers_read_the_command() {
        let profile = Profile::new(
            "pwsh",
            "PowerShell",
            r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#,
        );
        assert_eq!(profile.program_stem(), "pwsh");
        assert_eq!(profile.wsl_distro(), None);
        let profile = Profile::new("wsl-ubuntu", "Ubuntu", "wsl.exe -d Ubuntu");
        assert_eq!(profile.wsl_distro().as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn fallback_is_a_valid_profile() {
        let fallback = fallback_profile();
        assert!(fallback.id.is_valid_slug());
        assert!(fallback.command_line().is_ok());
    }
}
