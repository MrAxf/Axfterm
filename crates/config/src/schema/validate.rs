//! Validación de rangos y coherencia de [`Config`]. No toca el disco.

use super::containers::MAX_CONTAINER_CLI_CHARS;
use super::files::{
    MAX_ACTION_COMMAND_CHARS, MAX_FILE_PATTERNS, MAX_FILE_RULES, MAX_PATTERN_CHARS,
    MAX_RULE_ACTIONS,
};
use super::font_features::{MAX_FONT_FEATURES, parse_font_feature};
use super::git::{MAX_GIT_BINARY_CHARS, MAX_GIT_PAGER_CHARS};
use super::keymap::MAX_KEYMAP_ENTRIES;
use super::ranges;
use super::ssh::{MAX_SSH_BINARY_CHARS, MAX_SSH_EXCLUDES, MAX_SSH_HOST_CHARS};
use super::{CONFIG_SCHEMA_VERSION, Config, MAX_CUSTOM_AGENTS, MAX_SCROLLBACK_LINES};
use crate::error::ConfigError;
use crate::profiles::{
    MAX_PROFILE_COMMAND_CHARS, MAX_PROFILE_NAME_CHARS, MAX_PROFILES, is_slug, tokenize,
};
use std::collections::HashSet;
use std::ops::RangeInclusive;

impl Config {
    /// Valida rangos y coherencia. El primer error gana y nombra su campo.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version > CONFIG_SCHEMA_VERSION {
            return Err(ConfigError::FutureVersion {
                found: self.schema_version,
                max: CONFIG_SCHEMA_VERSION,
            });
        }
        if self.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(ConfigError::field(
                "schema_version",
                format!("debe ser {CONFIG_SCHEMA_VERSION}"),
            ));
        }
        self.validate_ui()?;
        self.validate_terminal()?;
        self.validate_profiles()?;
        self.validate_agents()?;
        self.validate_keymap()?;
        self.validate_files()?;
        self.validate_containers()?;
        self.validate_ports()?;
        self.validate_git()?;
        self.validate_ssh()
    }

    fn validate_ssh(&self) -> Result<(), ConfigError> {
        let ssh = &self.ssh;
        check_line("ssh.binary", &ssh.binary, MAX_SSH_BINARY_CHARS)?;
        if ssh.exclude.len() > MAX_SSH_EXCLUDES {
            return Err(ConfigError::field(
                "ssh.exclude",
                format!("admite como mucho {MAX_SSH_EXCLUDES} hosts"),
            ));
        }
        for host in &ssh.exclude {
            check_line("ssh.exclude", host, MAX_SSH_HOST_CHARS)?;
        }
        Ok(())
    }

    fn validate_git(&self) -> Result<(), ConfigError> {
        let git = &self.git;
        check_line("git.binary", &git.binary, MAX_GIT_BINARY_CHARS)?;
        // Se escribe tal cual en la shell de la pestaña (diff, push…).
        if git.binary.chars().any(char::is_whitespace) {
            return Err(ConfigError::field(
                "git.binary",
                "usa un nombre del PATH o una ruta sin espacios",
            ));
        }
        if !git.pager.trim().is_empty() {
            check_line("git.pager", &git.pager, MAX_GIT_PAGER_CHARS)?;
        }
        check_range("git.refresh_ms", git.refresh_ms, ranges::GIT_REFRESH_MS)
    }

    fn validate_ports(&self) -> Result<(), ConfigError> {
        check_range(
            "ports.refresh_ms",
            self.ports.refresh_ms,
            ranges::PORTS_REFRESH_MS,
        )
    }

    fn validate_containers(&self) -> Result<(), ConfigError> {
        let containers = &self.containers;
        check_line("containers.cli", &containers.cli, MAX_CONTAINER_CLI_CHARS)?;
        // Se escribe tal cual en la shell de la pestaña (logs, shell…).
        if containers.cli.chars().any(char::is_whitespace) {
            return Err(ConfigError::field(
                "containers.cli",
                "usa un nombre del PATH o una ruta sin espacios",
            ));
        }
        check_range(
            "containers.refresh_ms",
            containers.refresh_ms,
            ranges::CONTAINERS_REFRESH_MS,
        )?;
        check_range(
            "containers.logs_tail",
            containers.logs_tail,
            ranges::CONTAINERS_LOGS_TAIL,
        )
    }

    fn validate_ui(&self) -> Result<(), ConfigError> {
        if self.ui.theme.trim().is_empty() {
            return Err(ConfigError::field("ui.theme", "no puede estar vacío"));
        }
        check_optional_name("ui.font_family", self.ui.font_family.as_deref())?;
        check_range("ui.font_size", self.ui.font_size, ranges::UI_FONT_SIZE)?;
        check_range("ui.scale", self.ui.scale, ranges::UI_SCALE)
    }

    fn validate_terminal(&self) -> Result<(), ConfigError> {
        let terminal = &self.terminal;
        check_optional_name("terminal.font_family", terminal.font_family.as_deref())?;
        check_range(
            "terminal.font_size",
            terminal.font_size,
            ranges::TERMINAL_FONT_SIZE,
        )?;
        check_range(
            "terminal.line_height",
            terminal.line_height,
            ranges::TERMINAL_LINE_HEIGHT,
        )?;
        if terminal.scrollback_lines > MAX_SCROLLBACK_LINES {
            return Err(ConfigError::field(
                "terminal.scrollback_lines",
                format!(
                    "{} supera el máximo de {MAX_SCROLLBACK_LINES} líneas",
                    terminal.scrollback_lines
                ),
            ));
        }
        check_font_features(&terminal.font_features)?;
        check_range(
            "terminal.image_memory_mb",
            terminal.image_memory_mb,
            ranges::IMAGE_MEMORY_MB,
        )
    }

    fn validate_profiles(&self) -> Result<(), ConfigError> {
        if self.profiles.is_empty() {
            return Err(ConfigError::field("profiles", "declara al menos un perfil"));
        }
        if self.profiles.len() > MAX_PROFILES {
            return Err(ConfigError::field(
                "profiles",
                format!("admite como máximo {MAX_PROFILES} perfiles"),
            ));
        }
        let mut seen = HashSet::new();
        for (index, profile) in self.profiles.iter().enumerate() {
            let prefix = format!("profiles[{index}]");
            if !profile.id.is_valid_slug() {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    "usa un slug: minúsculas, dígitos, `-` o `_`",
                ));
            }
            if !seen.insert(profile.id.as_str()) {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    format!("el id `{}` está repetido", profile.id),
                ));
            }
            check_text(
                &format!("{prefix}.name"),
                &profile.name,
                MAX_PROFILE_NAME_CHARS,
            )?;
            check_text(
                &format!("{prefix}.command"),
                &profile.command,
                MAX_PROFILE_COMMAND_CHARS,
            )?;
            profile.command_line().map_err(|error| {
                ConfigError::field(format!("{prefix}.command"), error.to_string())
            })?;
            if let Some(target) = &profile.ssh {
                target.validate().map_err(|(field, message)| {
                    ConfigError::field(format!("{prefix}.ssh.{field}"), message)
                })?;
            }
            if let Some(icon) = &profile.icon {
                check_text(&format!("{prefix}.icon"), icon, MAX_PROFILE_COMMAND_CHARS)?;
            }
            for (agent, command) in &profile.agent_commands {
                let field = format!("{prefix}.agent_commands.{agent}");
                if !is_slug(agent) {
                    return Err(ConfigError::field(
                        field,
                        "la clave es el id del agente: minúsculas, dígitos, `-` o `_`",
                    ));
                }
                check_command(&field, command)?;
            }
        }
        if self.default_profile().is_none() {
            return Err(ConfigError::field(
                "terminal.default_profile",
                format!(
                    "`{}` no existe en [[profiles]]",
                    self.terminal.default_profile
                ),
            ));
        }
        Ok(())
    }

    fn validate_agents(&self) -> Result<(), ConfigError> {
        check_range(
            "agents.scan_interval_ms",
            self.agents.scan_interval_ms,
            ranges::SCAN_INTERVAL_MS,
        )?;
        if self.agents.custom.len() > MAX_CUSTOM_AGENTS {
            return Err(ConfigError::field(
                "agents.custom",
                format!("admite como máximo {MAX_CUSTOM_AGENTS} agentes"),
            ));
        }
        let mut seen = HashSet::new();
        for (index, agent) in self.agents.custom.iter().enumerate() {
            let prefix = format!("agents.custom[{index}]");
            if !is_slug(&agent.id) {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    "usa un slug: minúsculas, dígitos, `-` o `_`",
                ));
            }
            if !seen.insert(agent.id.as_str()) {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    format!("el id `{}` está repetido", agent.id),
                ));
            }
            check_text(
                &format!("{prefix}.label"),
                &agent.label,
                MAX_PROFILE_NAME_CHARS,
            )?;
            if agent.binaries.is_empty() && agent.script_markers.is_empty() {
                return Err(ConfigError::field(
                    format!("{prefix}.binaries"),
                    "declara al menos un ejecutable o un `script_markers`",
                ));
            }
            for (field, values) in [
                ("binaries", &agent.binaries),
                ("script_markers", &agent.script_markers),
            ] {
                if values.iter().any(|value| value.trim().is_empty()) {
                    return Err(ConfigError::field(
                        format!("{prefix}.{field}"),
                        "no admite valores vacíos",
                    ));
                }
            }
            if let Some(icon) = &agent.icon {
                check_text(&format!("{prefix}.icon"), icon, MAX_PROFILE_COMMAND_CHARS)?;
            }
            if let Some(command) = &agent.command {
                check_command(&format!("{prefix}.command"), command)?;
            }
        }
        Ok(())
    }

    fn validate_keymap(&self) -> Result<(), ConfigError> {
        let keymap = &self.keymap;
        if keymap.bindings.len() > MAX_KEYMAP_ENTRIES {
            return Err(ConfigError::field(
                "keymap",
                format!("admite como máximo {MAX_KEYMAP_ENTRIES} acciones"),
            ));
        }
        for action in keymap.unbind.iter().chain(keymap.bindings.keys()) {
            if !is_action_name(action) {
                return Err(ConfigError::field(
                    format!("keymap.{action}"),
                    "el nombre de acción solo admite letras, dígitos, `.`, `-` y `_`",
                ));
            }
        }
        for (action, chords) in &keymap.bindings {
            if chords.0.iter().any(|chord| chord.trim().is_empty()) {
                return Err(ConfigError::field(
                    format!("keymap.{action}"),
                    "un atajo no puede estar vacío",
                ));
            }
        }
        Ok(())
    }
}

impl Config {
    fn validate_files(&self) -> Result<(), ConfigError> {
        let files = &self.files;
        check_patterns("files.exclude", &files.exclude)?;
        if let Some(editor) = &files.editor {
            check_line("files.editor", editor, MAX_ACTION_COMMAND_CHARS)?;
        }
        if files.rules.len() > MAX_FILE_RULES {
            return Err(ConfigError::field(
                "files.rules",
                format!("admite como máximo {MAX_FILE_RULES} reglas"),
            ));
        }
        let mut seen = HashSet::new();
        for (index, rule) in files.rules.iter().enumerate() {
            let prefix = format!("files.rules[{index}]");
            if !is_slug(&rule.id) {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    "usa un slug: minúsculas, dígitos, `-` o `_`",
                ));
            }
            if !seen.insert(rule.id.as_str()) {
                return Err(ConfigError::field(
                    format!("{prefix}.id"),
                    format!("el id `{}` está repetido", rule.id),
                ));
            }
            check_text(
                &format!("{prefix}.name"),
                &rule.name,
                MAX_PROFILE_NAME_CHARS,
            )?;
            if rule.patterns.is_empty() {
                return Err(ConfigError::field(
                    format!("{prefix}.match"),
                    "declara al menos un patrón",
                ));
            }
            check_patterns(&format!("{prefix}.match"), &rule.patterns)?;
            if rule.actions.is_empty() {
                return Err(ConfigError::field(
                    format!("{prefix}.actions"),
                    "declara al menos una acción",
                ));
            }
            if rule.actions.len() > MAX_RULE_ACTIONS {
                return Err(ConfigError::field(
                    format!("{prefix}.actions"),
                    format!("admite como máximo {MAX_RULE_ACTIONS} acciones"),
                ));
            }
            if rule.actions.iter().filter(|action| action.default).count() > 1 {
                return Err(ConfigError::field(
                    format!("{prefix}.actions"),
                    "solo una acción puede ser `default`",
                ));
            }
            for (number, action) in rule.actions.iter().enumerate() {
                let field = format!("{prefix}.actions[{number}]");
                check_text(
                    &format!("{field}.label"),
                    &action.label,
                    MAX_PROFILE_NAME_CHARS,
                )?;
                check_line(
                    &format!("{field}.command"),
                    &action.command,
                    MAX_ACTION_COMMAND_CHARS,
                )?;
            }
        }
        Ok(())
    }
}

/// Lista de patrones de nombre: acotada, sin vacíos ni caracteres de control.
fn check_patterns(field: &str, patterns: &[String]) -> Result<(), ConfigError> {
    if patterns.len() > MAX_FILE_PATTERNS {
        return Err(ConfigError::field(
            field,
            format!("admite como máximo {MAX_FILE_PATTERNS} patrones"),
        ));
    }
    for pattern in patterns {
        check_line(field, pattern, MAX_PATTERN_CHARS)?;
    }
    Ok(())
}

/// Texto de una sola línea: un salto de línea en un comando que se escribe en
/// la terminal ejecutaría más de lo que se ve.
fn check_line(field: &str, value: &str, max_chars: usize) -> Result<(), ConfigError> {
    check_text(field, value, max_chars)?;
    if value.chars().any(char::is_control) {
        return Err(ConfigError::field(
            field,
            "no admite saltos de línea ni caracteres de control",
        ));
    }
    Ok(())
}

fn is_action_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | ':')
        })
}

fn check_range<T: PartialOrd + std::fmt::Display>(
    field: &str,
    value: T,
    range: RangeInclusive<T>,
) -> Result<(), ConfigError> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(ConfigError::field(
        field,
        format!(
            "{value} está fuera del rango {}–{}",
            range.start(),
            range.end()
        ),
    ))
}

fn check_text(field: &str, value: &str, max_chars: usize) -> Result<(), ConfigError> {
    if value.trim().is_empty() {
        return Err(ConfigError::field(field, "no puede estar vacío"));
    }
    if value.chars().count() > max_chars {
        return Err(ConfigError::field(
            field,
            format!("admite como máximo {max_chars} caracteres"),
        ));
    }
    Ok(())
}

/// Una línea de ejecutable + argumentos, no vacía y tokenizable.
fn check_command(field: &str, value: &str) -> Result<(), ConfigError> {
    check_text(field, value, MAX_PROFILE_COMMAND_CHARS)?;
    tokenize(value).map_err(|error| ConfigError::field(field, error.to_string()))?;
    Ok(())
}

fn check_font_features(features: &[String]) -> Result<(), ConfigError> {
    const FIELD: &str = "terminal.font_features";
    if features.len() > MAX_FONT_FEATURES {
        return Err(ConfigError::field(
            FIELD,
            format!("admite como máximo {MAX_FONT_FEATURES} entradas"),
        ));
    }
    match features
        .iter()
        .find(|entry| parse_font_feature(entry).is_none())
    {
        Some(entry) => Err(ConfigError::field(
            FIELD,
            format!(
                "«{entry}» no es una feature válida: usa una etiqueta de 4 caracteres \
                 como \"ss01\", \"cv05=2\" o \"-calt\""
            ),
        )),
        None => Ok(()),
    }
}

fn check_optional_name(field: &str, value: Option<&str>) -> Result<(), ConfigError> {
    value.map_or(Ok(()), |value| {
        check_text(field, value, MAX_PROFILE_NAME_CHARS)
    })
}

#[cfg(test)]
mod tests;
