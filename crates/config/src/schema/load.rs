//! Carga de `config.toml`: parseo con línea/columna, primer arranque y
//! recuperación ante archivos dañados.
//!
//! - Archivo ausente: se descubre el sistema y se escribe la plantilla una
//!   sola vez, de forma atómica.
//! - Versión futura: error claro; el archivo no se toca y se usan defaults.
//! - Archivo dañado o inválido: backup fechado, aviso y defaults.
//!
//! Todo es E/S bloqueante y el descubrimiento puede lanzar `wsl.exe`: el
//! llamador lo ejecuta fuera del hilo de UI.

use super::template::default_template;
use super::{CONFIG_SCHEMA_VERSION, Config, MAX_CONFIG_BYTES};
use crate::error::ConfigError;
use crate::fs_util::{backup_file, read_bounded, write_atomic};
use crate::profiles::{Discovery, discover};
use std::path::Path;

/// Resultado de [`load_or_create`]: siempre trae una configuración válida.
#[derive(Clone, Debug)]
pub struct LoadedConfig {
    /// Configuración efectiva.
    pub config: Config,
    /// Aviso accionable para la UI (recuperación, versión futura, escritura
    /// fallida).
    pub warning: Option<String>,
    /// `true` si la configuración se leyó del archivo del usuario.
    pub from_file: bool,
    /// `true` si en este arranque se escribió la plantilla inicial.
    pub created: bool,
}

/// Parsea y valida un documento. `label` identifica el origen en los errores.
///
/// Si `terminal.default_profile` falta, se usa el primer perfil.
pub fn parse_str(source: &str, label: &str) -> Result<Config, ConfigError> {
    let table: toml::Table =
        toml::from_str(source).map_err(|error| parse_error(&error, source, label))?;
    // La versión futura se comprueba antes que la forma: un archivo de otra
    // build puede traer campos que esta no conoce.
    if let Some(version) = table
        .get("schema_version")
        .and_then(toml::Value::as_integer)
        && version > i64::from(CONFIG_SCHEMA_VERSION)
    {
        return Err(ConfigError::FutureVersion {
            found: u32::try_from(version).unwrap_or(u32::MAX),
            max: CONFIG_SCHEMA_VERSION,
        });
    }
    let mut config: Config =
        toml::from_str(source).map_err(|error| parse_error(&error, source, label))?;
    // Un perfil SSH no lleva `command`: se deriva de su tabla `ssh`.
    if let Some(index) = config
        .profiles
        .iter()
        .position(|profile| profile.ssh.is_some() && !profile.command.is_empty())
    {
        return Err(ConfigError::field(
            format!("profiles[{index}].command"),
            "un perfil con [profiles.ssh] no lleva command: se calcula solo",
        ));
    }
    config.derive_ssh_commands();
    if config.terminal.default_profile.is_empty()
        && let Some(first) = config.profiles.first()
    {
        config.terminal.default_profile = first.id.clone();
    }
    config.validate()?;
    Ok(config)
}

/// Lee y valida `path`. `Ok(None)` si no existe. Para hot reload: no escribe
/// ni descubre nada.
pub fn load(path: &Path) -> Result<Option<Config>, ConfigError> {
    let Some(source) = read_source(path)? else {
        return Ok(None);
    };
    parse_str(&source, &path.display().to_string()).map(Some)
}

/// Carga `path` o lo crea con la plantilla y los perfiles del sistema.
pub fn load_or_create(path: &Path) -> LoadedConfig {
    load_or_create_with(path, discover)
}

/// [`load_or_create`] con un descubrimiento inyectado. `discover` solo se
/// llama si hace falta (primer arranque o recuperación).
pub fn load_or_create_with(path: &Path, discover: impl FnOnce() -> Discovery) -> LoadedConfig {
    let source = match read_source(path) {
        Ok(Some(source)) => source,
        Ok(None) => return create(path, &discover()),
        Err(error) => return recover(path, error, &discover()),
    };
    match parse_str(&source, &path.display().to_string()) {
        Ok(config) => LoadedConfig {
            config,
            warning: None,
            from_file: true,
            created: false,
        },
        Err(error @ ConfigError::FutureVersion { .. }) => LoadedConfig {
            config: defaults(&discover()),
            warning: Some(format!(
                "{error} Se usan valores por defecto sin modificar el archivo."
            )),
            from_file: false,
            created: false,
        },
        Err(error) => recover(path, error, &discover()),
    }
}

/// Configuración por defecto con los perfiles descubiertos.
fn defaults(discovery: &Discovery) -> Config {
    Config::with_profiles(discovery.profiles_only(), Some(discovery.default_profile()))
}

fn create(path: &Path, discovery: &Discovery) -> LoadedConfig {
    let template = default_template(discovery);
    let config = match parse_str(&template, "plantilla") {
        Ok(config) => config,
        Err(error) => {
            tracing::error!("la plantilla inicial no es válida: {error}");
            defaults(discovery)
        }
    };
    let warning = match write_atomic(path, template.as_bytes()) {
        Ok(()) => {
            tracing::info!("config.toml creado con {} perfiles", config.profiles.len());
            None
        }
        Err(error) => Some(format!(
            "No se pudo escribir {} ({error}); se usa la configuración en memoria.",
            path.display()
        )),
    };
    LoadedConfig {
        config,
        warning,
        from_file: false,
        created: true,
    }
}

fn recover(path: &Path, error: ConfigError, discovery: &Discovery) -> LoadedConfig {
    let warning = match backup_file(path) {
        Ok(Some(backup)) => format!(
            "config.toml no es válido ({error}). Se apartó como {} y se usan valores por defecto.",
            backup.display()
        ),
        Ok(None) => format!("config.toml no es válido ({error}); se usan valores por defecto."),
        Err(backup_error) => format!(
            "config.toml no es válido ({error}) y no se pudo apartar ({backup_error}); se usan valores por defecto."
        ),
    };
    tracing::warn!("{warning}");
    LoadedConfig {
        config: defaults(discovery),
        warning: Some(warning),
        from_file: false,
        created: false,
    }
}

/// Lee el texto actual de `config.toml` con el tope de tamaño.
pub(crate) fn read_source(path: &Path) -> Result<Option<String>, ConfigError> {
    read_bounded(path, MAX_CONFIG_BYTES).map_err(|error| {
        if error.kind() == std::io::ErrorKind::FileTooLarge {
            ConfigError::TooLarge {
                limit: MAX_CONFIG_BYTES,
            }
        } else {
            ConfigError::io(path, &error)
        }
    })
}

fn parse_error(error: &toml::de::Error, source: &str, label: &str) -> ConfigError {
    let (line, column) = error
        .span()
        .map(|span| line_column(source, span.start))
        .unwrap_or((1, 1));
    ConfigError::Parse {
        path: label.to_owned(),
        message: error.message().trim().to_owned(),
        line,
        column,
    }
}

fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(1, |tail| tail.chars().count() + 1);
    (line, column)
}

#[cfg(test)]
mod tests;
