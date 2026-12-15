//! Modo askpass del ejecutable: `ssh` lo lanza con el prompt como argumento.
//!
//! Lee el canal y el token del entorno, envía el prompt a la ventana de
//! Axfterm y escribe la respuesta en la salida estándar. Sale con 0 si hay
//! respuesta y con 1 si se canceló o no hay ventana que pregunte; `ssh` toma
//! esto último como un fallo de autenticación.

use std::ffi::OsString;
use std::io::{BufReader, Write as _};

use zeroize::Zeroizing;

use crate::protocol::{self, Reply, Request};
use crate::{AskpassError, ENDPOINT_ENV, TOKEN_ENV, pipe};

/// Ejecuta el modo askpass con los argumentos del proceso (sin el
/// ejecutable). Devuelve el código de salida.
pub fn run(args: &[OsString]) -> i32 {
    let prompt = args
        .iter()
        .find(|arg| *arg != "--askpass")
        .map(|arg| arg.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (Some(endpoint), Some(token)) = (
        std::env::var(ENDPOINT_ENV).ok(),
        std::env::var(TOKEN_ENV).ok(),
    ) else {
        return 1;
    };
    match ask(&endpoint, &token, &prompt) {
        Ok(Some(answer)) => {
            let mut line = Zeroizing::new(Vec::with_capacity(answer.len() + 1));
            line.extend_from_slice(answer.as_bytes());
            line.push(b'\n');
            let mut stdout = std::io::stdout().lock();
            if stdout
                .write_all(&line)
                .and_then(|()| stdout.flush())
                .is_ok()
            {
                0
            } else {
                1
            }
        }
        Ok(None) | Err(_) => 1,
    }
}

/// Pide una respuesta al servidor. `Ok(None)` si se canceló o se rechazó.
pub fn ask(
    endpoint: &str,
    token: &str,
    prompt: &str,
) -> Result<Option<Zeroizing<String>>, AskpassError> {
    let mut file = pipe::connect(endpoint)?;
    protocol::write_line(
        &mut file,
        &Request::new(token.to_owned(), prompt.to_owned()),
    )?;
    let mut reply: Reply = protocol::read_line(&mut BufReader::new(&file))?;
    if !reply.ok {
        return Ok(None);
    }
    Ok(Some(Zeroizing::new(std::mem::take(&mut reply.answer))))
}
