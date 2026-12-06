//! Contenedores de Axfterm, sin GPUI.
//!
//! - [`Engine`]: dónde corre el CLI (local o dentro de una distro WSL).
//! - [`cli`]: ejecución sin ventana y con timeout, y errores accionables.
//! - [`inspect`]: lista completa con `ps` + `inspect` en JSON.
//! - [`ownership`]: a qué proyecto pertenece cada contenedor.
//! - [`correlate`]: atribución por el proceso del CLI que lo creó.
//! - [`tree`]: filas del árbol (stacks de Compose → servicios).
//! - [`compose`]: fichero Compose en la raíz del proyecto.
//!
//! Todo lo que lanza procesos bloquea: se llama desde el executor de fondo,
//! nunca desde el hilo de UI.

pub mod cli;
pub mod compose;
pub mod correlate;
mod engine;
pub mod inspect;
mod model;
pub mod ownership;
mod time;
pub mod tree;

pub use cli::CliError;
pub use engine::Engine;
pub use model::{ComposeInfo, Container, ContainerState, PortBinding};
pub use time::parse_rfc3339;
