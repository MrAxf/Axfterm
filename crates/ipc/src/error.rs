//! Errores del canal local.

/// Error al crear el canal, conectarse o generar un token.
#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    /// La plataforma aún no tiene canal local.
    #[error("el canal local no está disponible en esta plataforma")]
    Unsupported,
    /// Fallo del sistema operativo.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// No se pudo generar un valor aleatorio.
    #[error("sin aleatoriedad del sistema: {0}")]
    Random(String),
}
