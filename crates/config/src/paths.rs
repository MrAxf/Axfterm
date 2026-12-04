//! Rutas nativas de configuración, sesión, temas y logs.
//!
//! - Windows: `%APPDATA%\<dir>`.
//! - macOS: `~/Library/Application Support/<dir>`.
//! - Linux y otros Unix: `$XDG_CONFIG_HOME/<dir>` o `~/.config/<dir>`.
//!
//! `<dir>` es `axfterm-next` en producción y `axfterm-next-dev` en builds con
//! `debug_assertions` sin la feature `stable`, para que desarrollo y
//! producción no compartan nunca estado. `AXFTERM_CONFIG_DIR` (absoluta) manda
//! sobre todo lo anterior; existe para tests, diagnóstico e instancias
//! aisladas.

use std::ffi::OsString;
use std::path::PathBuf;

/// Variable de entorno que fija el directorio de configuración.
pub const CONFIG_DIR_ENV: &str = "AXFTERM_CONFIG_DIR";

/// Error al resolver el directorio de configuración.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// La variable de entorno existe pero es relativa o vacía.
    #[error("AXFTERM_CONFIG_DIR debe ser una ruta absoluta: {0}")]
    InvalidOverride(String),
    /// La plataforma no expone el directorio base esperado.
    #[error("no se pudo resolver el directorio de configuración ({0} no está definido)")]
    MissingBase(&'static str),
    /// No se pudo crear un directorio.
    #[error("no se pudo crear {path}: {message}")]
    Io {
        /// Directorio.
        path: String,
        /// Detalle.
        message: String,
    },
}

/// Canal con el que se compiló el binario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Build de release o con la feature `stable`.
    Stable,
    /// Build de desarrollo (`debug_assertions` sin `stable`).
    Dev,
}

impl Channel {
    /// Canal de la build actual.
    pub const fn current() -> Self {
        if cfg!(feature = "stable") || !cfg!(debug_assertions) {
            Self::Stable
        } else {
            Self::Dev
        }
    }

    /// Nombre del directorio dentro de la raíz de configuración.
    pub const fn directory_name(self) -> &'static str {
        match self {
            Self::Stable => "axfterm-next",
            Self::Dev => "axfterm-next-dev",
        }
    }
}

/// Rutas de estado de Axfterm, todas bajo un mismo directorio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigPaths {
    /// Directorio raíz de estado.
    pub dir: PathBuf,
    /// `<dir>/config.toml`.
    pub config: PathBuf,
    /// `<dir>/session.json`.
    pub session: PathBuf,
    /// `<dir>/themes`.
    pub themes: PathBuf,
    /// `<dir>/logs`.
    pub logs: PathBuf,
    /// `<dir>/history`: historial de cada terminal entre ejecuciones.
    pub history: PathBuf,
}

impl ConfigPaths {
    /// Rutas bajo un directorio concreto (tests, Studio, diagnóstico).
    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self {
            config: dir.join("config.toml"),
            session: dir.join("session.json"),
            themes: dir.join("themes"),
            logs: dir.join("logs"),
            history: dir.join("history"),
            dir,
        }
    }

    /// Rutas efectivas del proceso: `AXFTERM_CONFIG_DIR` o el directorio del
    /// canal actual. No crea nada en disco.
    pub fn resolve() -> Result<Self, PathError> {
        config_dir().map(Self::in_dir)
    }

    /// Crea el directorio raíz, `themes/` y `logs/` si faltan.
    pub fn ensure(&self) -> Result<(), PathError> {
        for dir in [&self.dir, &self.themes, &self.logs] {
            std::fs::create_dir_all(dir).map_err(|error| PathError::Io {
                path: dir.display().to_string(),
                message: error.to_string(),
            })?;
        }
        Ok(())
    }
}

/// Directorio de configuración efectivo (override o canal actual).
pub fn config_dir() -> Result<PathBuf, PathError> {
    resolve_dir(Channel::current(), &|name| std::env::var_os(name))
}

/// Directorio por defecto de un canal, sin aplicar `AXFTERM_CONFIG_DIR`.
pub fn default_config_dir(channel: Channel) -> Result<PathBuf, PathError> {
    Ok(config_root(&|name| std::env::var_os(name))?.join(channel.directory_name()))
}

/// Resolución pura sobre un entorno inyectado.
fn resolve_dir(
    channel: Channel,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, PathError> {
    if let Some(value) = env(CONFIG_DIR_ENV) {
        let path = PathBuf::from(&value);
        if value.is_empty() || !path.is_absolute() {
            return Err(PathError::InvalidOverride(
                value.to_string_lossy().into_owned(),
            ));
        }
        return Ok(path);
    }
    Ok(config_root(env)?.join(channel.directory_name()))
}

/// Raíz de configuración de la plataforma.
fn config_root(env: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, PathError> {
    #[cfg(windows)]
    {
        env("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .ok_or(PathError::MissingBase("APPDATA"))
    }

    #[cfg(target_os = "macos")]
    {
        let home = env("HOME").ok_or(PathError::MissingBase("HOME"))?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support"))
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(xdg) = env("XDG_CONFIG_HOME").map(PathBuf::from)
            && xdg.is_absolute()
        {
            return Ok(xdg);
        }
        let home = env("HOME").ok_or(PathError::MissingBase("HOME"))?;
        Ok(PathBuf::from(home).join(".config"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_with(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(String, OsString)> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), OsString::from(value)))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        }
    }

    fn absolute(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    #[test]
    fn override_must_be_absolute() {
        let env = env_with(&[(CONFIG_DIR_ENV, "relativo/axfterm")]);
        let error = resolve_dir(Channel::Dev, &env).expect_err("ruta relativa");
        assert!(matches!(error, PathError::InvalidOverride(_)));
        let env = env_with(&[(CONFIG_DIR_ENV, "")]);
        assert!(resolve_dir(Channel::Dev, &env).is_err());
    }

    #[test]
    fn override_wins_over_the_channel() {
        let base = absolute("axf-override");
        let text = base.to_string_lossy().into_owned();
        let env = env_with(&[(CONFIG_DIR_ENV, &text)]);
        assert_eq!(resolve_dir(Channel::Stable, &env).expect("override"), base);
    }

    #[test]
    fn channels_use_separate_directories() {
        let root = absolute("axf-root");
        let text = root.to_string_lossy().into_owned();
        let env = env_with(&[
            ("APPDATA", &text),
            ("HOME", &text),
            ("XDG_CONFIG_HOME", &text),
        ]);
        let stable = resolve_dir(Channel::Stable, &env).expect("stable");
        let dev = resolve_dir(Channel::Dev, &env).expect("dev");
        assert_eq!(stable.file_name(), Some("axfterm-next".as_ref()));
        assert_eq!(dev.file_name(), Some("axfterm-next-dev".as_ref()));
        assert_eq!(stable.parent(), dev.parent());
    }

    #[test]
    fn missing_base_is_an_error() {
        let env = env_with(&[]);
        assert!(matches!(
            resolve_dir(Channel::Stable, &env),
            Err(PathError::MissingBase(_))
        ));
    }

    #[test]
    fn current_channel_follows_build_flags() {
        let expected = if cfg!(feature = "stable") || !cfg!(debug_assertions) {
            Channel::Stable
        } else {
            Channel::Dev
        };
        assert_eq!(Channel::current(), expected);
    }

    #[test]
    fn paths_live_under_the_directory_and_ensure_creates_them() {
        let dir = crate::fs_util::test_dir("paths");
        let paths = ConfigPaths::in_dir(&dir);
        assert_eq!(paths.config, dir.join("config.toml"));
        assert_eq!(paths.session, dir.join("session.json"));
        assert_eq!(paths.themes, dir.join("themes"));
        assert_eq!(paths.logs, dir.join("logs"));
        paths.ensure().expect("crea");
        assert!(paths.themes.is_dir() && paths.logs.is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }
}
