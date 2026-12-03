//! Rutas nativas de configuración y sesión (ADR 0004).
//!
//! Windows primero; macOS y Linux quedan tras `cfg` y se mantienen portables.
//! `AXFTERM_CONFIG_DIR` existe para tests y diagnóstico, no como modo portable
//! de producto.

use std::path::PathBuf;

/// Error al resolver el directorio de configuración.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// La variable de entorno existe pero es una ruta relativa o vacía.
    #[error("AXFTERM_CONFIG_DIR debe ser una ruta absoluta: {0}")]
    InvalidOverride(String),
    /// La plataforma no expone el directorio base esperado.
    #[error("no se pudo resolver el directorio de configuración ({0} no está definido)")]
    MissingBase(&'static str),
    /// No se pudo crear el directorio.
    #[error("no se pudo crear el directorio de configuración: {0}")]
    Io(String),
}

/// Canal con el que se compiló el binario.
///
/// La app empaquetada (`scripts/package.ps1`) activa la feature `stable`. Una
/// build local, aunque sea en release, se queda en `Dev` y usa su propio
/// directorio para no compartir sesión, historial ni logs con producción.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Artefacto empaquetado que se instala o se distribuye.
    Stable,
    /// Build local de desarrollo, pruebas o diagnóstico.
    Dev,
}

/// Canal de compilación actual.
pub const fn channel() -> Channel {
    if cfg!(feature = "stable") {
        Channel::Stable
    } else {
        Channel::Dev
    }
}

impl Channel {
    /// Nombre del directorio dentro de la raíz de configuración.
    const fn directory_name(self) -> &'static str {
        match self {
            Channel::Stable => "axfterm",
            Channel::Dev => "axfterm-dev",
        }
    }
}

/// Directorio de configuración por defecto de un canal, sin aplicar
/// `AXFTERM_CONFIG_DIR`.
pub fn default_config_dir(channel: Channel) -> Result<PathBuf, PathError> {
    Ok(config_root()?.join(channel.directory_name()))
}

/// Directorio de configuración de Axfterm.
///
/// `AXFTERM_CONFIG_DIR` (absoluto) manda sobre el canal; se usa en tests,
/// diagnóstico y para aislar instancias como Studio.
pub fn config_dir() -> Result<PathBuf, PathError> {
    if let Some(value) = std::env::var_os("AXFTERM_CONFIG_DIR") {
        let path = PathBuf::from(&value);
        if !path.is_absolute() || value.is_empty() {
            return Err(PathError::InvalidOverride(
                value.to_string_lossy().into_owned(),
            ));
        }
        return Ok(path);
    }

    default_config_dir(channel())
}

/// Raíz de configuración de la plataforma.
fn config_root() -> Result<PathBuf, PathError> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA").ok_or(PathError::MissingBase("APPDATA"))?;
        Ok(PathBuf::from(base))
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or(PathError::MissingBase("HOME"))?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support"))
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let xdg = PathBuf::from(xdg);
            if xdg.is_absolute() {
                return Ok(xdg);
            }
        }
        let home = std::env::var_os("HOME").ok_or(PathError::MissingBase("HOME"))?;
        Ok(PathBuf::from(home).join(".config"))
    }
}

/// Directorio de temas de usuario (`<config>/themes`).
pub fn themes_dir() -> Result<PathBuf, PathError> {
    Ok(config_dir()?.join("themes"))
}

/// Ruta de `config.toml`.
pub fn config_path() -> Result<PathBuf, PathError> {
    Ok(config_dir()?.join("config.toml"))
}

/// Ruta de `session.json`.
pub fn session_path() -> Result<PathBuf, PathError> {
    Ok(config_dir()?.join("session.json"))
}

/// Directorio de instantáneas de terminal (`<config>/scrollback`).
pub fn scrollback_dir() -> Result<PathBuf, PathError> {
    Ok(config_dir()?.join("scrollback"))
}

/// Directorio de logs y crash reports (`<config>/logs`, M9).
pub fn logs_dir() -> Result<PathBuf, PathError> {
    Ok(config_dir()?.join("logs"))
}

/// Crea el directorio de configuración si hace falta.
pub fn ensure_config_dir() -> Result<PathBuf, PathError> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir).map_err(|error| PathError::Io(error.to_string()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Las variables de entorno son globales al proceso; serializa los tests
    // que las tocan.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn override_must_be_absolute() {
        let _guard = ENV_LOCK.lock().expect("lock");
        // SAFETY: test serializado; nadie más lee esta variable en el crate.
        unsafe { std::env::set_var("AXFTERM_CONFIG_DIR", "relativo/axfterm") };
        let error = config_dir().expect_err("debe rechazar ruta relativa");
        assert!(matches!(error, PathError::InvalidOverride(_)));
        unsafe { std::env::remove_var("AXFTERM_CONFIG_DIR") };
    }

    #[test]
    fn session_and_themes_live_under_the_override() {
        let _guard = ENV_LOCK.lock().expect("lock");
        let base = std::env::temp_dir().join("axfterm-paths-test");
        // SAFETY: test serializado.
        unsafe { std::env::set_var("AXFTERM_CONFIG_DIR", &base) };
        assert_eq!(themes_dir().expect("themes"), base.join("themes"));
        assert_eq!(config_path().expect("config"), base.join("config.toml"));
        assert_eq!(session_path().expect("session"), base.join("session.json"));
        assert_eq!(logs_dir().expect("logs"), base.join("logs"));
        assert_eq!(ensure_config_dir().expect("crea"), base);
        assert!(base.is_dir());
        unsafe { std::env::remove_var("AXFTERM_CONFIG_DIR") };
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn channels_have_separate_default_dirs() {
        let stable = default_config_dir(Channel::Stable).expect("stable");
        let dev = default_config_dir(Channel::Dev).expect("dev");
        assert_eq!(
            stable.file_name().and_then(|name| name.to_str()),
            Some("axfterm")
        );
        assert_eq!(
            dev.file_name().and_then(|name| name.to_str()),
            Some("axfterm-dev")
        );
        assert_eq!(stable.parent(), dev.parent());
    }

    #[test]
    fn channel_matches_the_compile_feature() {
        #[cfg(feature = "stable")]
        assert_eq!(channel(), Channel::Stable);
        #[cfg(not(feature = "stable"))]
        assert_eq!(channel(), Channel::Dev);
    }
}
