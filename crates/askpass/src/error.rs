//! Errores del askpass.

/// Error al arrancar el servidor o al hablar con él.
#[derive(Debug, thiserror::Error)]
pub enum AskpassError {
    /// La plataforma aún no tiene canal local.
    #[error("el askpass no está disponible en esta plataforma")]
    Unsupported,
    /// Fallo del sistema operativo.
    #[error("askpass: {0}")]
    Io(#[from] std::io::Error),
    /// No se pudo generar un valor aleatorio.
    #[error("askpass: sin aleatoriedad del sistema: {0}")]
    Random(String),
    /// Mensaje mal formado.
    #[error("askpass: mensaje inválido")]
    Protocol,
}
