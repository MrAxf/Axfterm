//! Errores de la lectura de puertos y del cierre de procesos.

/// Error de [`crate::list`] o [`crate::kill_tree`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PortsError {
    /// La plataforma aún no tiene lector de puertos.
    #[error("la lista de puertos aún no está disponible en esta plataforma")]
    Unsupported,
    /// La llamada al sistema falló (código del sistema).
    #[error("el sistema no devolvió la tabla de puertos (código {0})")]
    Os(u32),
    /// Proceso protegido: el sistema o el propio Axfterm.
    #[error("el proceso {0} está protegido y no se cierra desde aquí")]
    Protected(u32),
    /// No se pudieron leer los puertos de una distro WSL.
    #[error("WSL: {0}")]
    Wsl(String),
    /// `taskkill`/`kill` falló; lleva su salida.
    #[error("no se pudo cerrar el proceso: {0}")]
    KillFailed(String),
}
