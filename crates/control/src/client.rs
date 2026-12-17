//! Cliente: una conexión por petición, con el canal y el token del entorno.

use std::io::BufReader;

use crate::protocol::{self, Answer, Call, Failure, Reply, Request, VERSION};
use crate::{ENDPOINT_ENV, ENV_FLAG, TOKEN_ENV};

/// Error de una petición.
#[derive(Debug, thiserror::Error)]
pub enum CallError {
    /// El proceso no corre en una terminal de Axfterm.
    #[error("esta terminal no la ha abierto Axfterm (o `[control] enabled` es false)")]
    Outside,
    /// La ventana no responde: se cerró o el canal falló.
    #[error("no se pudo hablar con Axfterm: {0}")]
    Channel(String),
    /// Axfterm rechazó la petición.
    #[error(transparent)]
    Refused(#[from] Failure),
}

/// Cliente de la ventana que abrió esta terminal.
pub struct ControlClient {
    endpoint: String,
    token: String,
}

impl std::fmt::Debug for ControlClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ControlClient")
            .finish_non_exhaustive()
    }
}

impl ControlClient {
    /// Cliente con canal y token explícitos.
    pub fn new(endpoint: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            token: token.into(),
        }
    }

    /// Cliente con el entorno de la terminal.
    pub fn from_env() -> Result<Self, CallError> {
        let read = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        if read(ENV_FLAG).as_deref() != Some("1") {
            return Err(CallError::Outside);
        }
        match (read(ENDPOINT_ENV), read(TOKEN_ENV)) {
            (Some(endpoint), Some(token)) => Ok(Self { endpoint, token }),
            _ => Err(CallError::Outside),
        }
    }

    /// Envía una petición y espera su respuesta (bloqueante).
    pub fn call(&self, call: Call) -> Result<Answer, CallError> {
        let channel = |error: &dyn std::fmt::Display| CallError::Channel(error.to_string());
        let file = axf_ipc::connect(&self.endpoint).map_err(|error| channel(&error))?;
        let request = Request {
            v: VERSION,
            token: self.token.clone(),
            call,
        };
        protocol::write_line(&mut &file, &request).map_err(|error| channel(&error))?;
        let reply: Reply =
            protocol::read_line(&mut BufReader::new(&file)).map_err(|error| channel(&error))?;
        match reply {
            Reply::Ok(answer) => Ok(answer),
            Reply::Error(failure) => Err(failure.into()),
        }
    }
}
