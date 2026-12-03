//! Errores de carga, validación y escritura de `config.toml`.

/// Error accionable de configuración.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// TOML inválido o de tipo incorrecto, con línea y columna.
    #[error("{path}: {message} (línea {line}, columna {column})")]
    Parse {
        /// Archivo o etiqueta del origen.
        path: String,
        /// Mensaje de `toml`.
        message: String,
        /// Línea 1-based.
        line: usize,
        /// Columna 1-based.
        column: usize,
    },
    /// Valor fuera de rango o incoherente.
    #[error("config.toml: campo `{field}`: {message}")]
    Field {
        /// Ruta del campo (`ui.font_size`, `profiles[0].id`).
        field: String,
        /// Detalle accionable.
        message: String,
    },
    /// El archivo viene de una versión posterior de Axfterm.
    #[error(
        "config.toml usa schema_version {found}; esta build entiende hasta {max}. Actualiza Axfterm."
    )]
    FutureVersion {
        /// Versión encontrada.
        found: u32,
        /// Versión máxima soportada.
        max: u32,
    },
    /// Error de E/S.
    #[error("{path}: {message}")]
    Io {
        /// Archivo.
        path: String,
        /// Detalle.
        message: String,
    },
    /// Archivo por encima del tope.
    #[error("config.toml supera el límite de {limit} bytes")]
    TooLarge {
        /// Tope en bytes.
        limit: u64,
    },
    /// El archivo cambió fuera de la app mientras se preparaba una escritura.
    #[error(
        "{path} cambió fuera de Axfterm; no se escribió nada. Recarga o confirma la sobrescritura."
    )]
    Conflict {
        /// Archivo afectado.
        path: String,
    },
}

impl ConfigError {
    /// Atajo para [`ConfigError::Field`].
    pub(crate) fn field(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Field {
            field: field.into(),
            message: message.into(),
        }
    }

    /// Atajo para [`ConfigError::Io`].
    pub(crate) fn io(path: &std::path::Path, error: &std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        }
    }
}
