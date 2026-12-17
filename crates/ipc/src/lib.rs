//! Canal local entre Axfterm y los procesos de sus pestañas.
//!
//! - [`pipe`]: named pipe de Windows con acceso solo para el dueño.
//! - [`token`]: tokens aleatorios por pestaña y su registro.
//!
//! No define mensajes: cada protocolo (`axf_askpass`, `axf_control`) pone los
//! suyos. El crate no conoce GPUI ni el resto de Axfterm.

mod error;
pub mod pipe;
pub mod token;

pub use error::IpcError;
pub use pipe::{Connection, Listener, connect, endpoint_name};
pub use token::{Token, TokenRegistry};
