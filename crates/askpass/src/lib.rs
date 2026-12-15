//! Askpass de Axfterm.
//!
//! `ssh` pide contraseñas y passphrases a un programa externo cuando
//! `SSH_ASKPASS` lo nombra y `SSH_ASKPASS_REQUIRE=force`. Axfterm se nombra a
//! sí mismo: en ese modo ([`client`]) el ejecutable reenvía el prompt por un
//! canal local ([`server`]) a la ventana, que lo muestra en un modal, y
//! escribe la respuesta en su salida estándar para `ssh`.
//!
//! Nada se guarda: cada respuesta vive lo justo para enviarse y se borra de
//! memoria ([`zeroize`]). El canal es un named pipe local con acceso solo
//! para el usuario, y cada pestaña lleva un token propio; un cliente sin
//! token válido no recibe nada. Nunca se registra un prompt ni una respuesta.
//!
//! El crate no conoce GPUI ni el resto de Axfterm.

pub mod client;
mod error;
mod pipe;
mod protocol;
pub mod server;
mod token;

pub use error::AskpassError;
pub use server::{AskpassEvent, AskpassRequest, AskpassServer, RequestId};
pub use token::Token;
pub use zeroize::Zeroizing;

/// Variable con el nombre del canal local del servidor.
pub const ENDPOINT_ENV: &str = "AXF_ASKPASS_ENDPOINT";
/// Variable con el token de la pestaña.
pub const TOKEN_ENV: &str = "AXF_ASKPASS_TOKEN";

/// `true` si el proceso actual fue lanzado por `ssh` como askpass de una
/// pestaña de Axfterm: lleva el token en el entorno y un único argumento (el
/// prompt), o `--askpass <prompt>` para pruebas.
pub fn is_askpass_invocation(args: &[std::ffi::OsString]) -> bool {
    if args.first().is_some_and(|arg| arg == "--askpass") {
        return true;
    }
    args.len() == 1 && std::env::var_os(TOKEN_ENV).is_some_and(|token| !token.is_empty())
}
