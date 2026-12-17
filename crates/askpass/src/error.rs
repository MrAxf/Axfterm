//! Errores del askpass.

/// Error al arrancar el servidor o al hablar con él.
#[derive(Debug, thiserror::Error)]
pub enum AskpassError {
    /// Fallo del canal local.
    #[error("askpass: {0}")]
    Ipc(#[from] axf_ipc::IpcError),
    /// Fallo del sistema operativo.
    #[error("askpass: {0}")]
    Io(#[from] std::io::Error),
    /// Mensaje mal formado.
    #[error("askpass: mensaje inválido")]
    Protocol,
}
