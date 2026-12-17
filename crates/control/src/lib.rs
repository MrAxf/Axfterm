//! Control de Axfterm desde sus propias terminales.
//!
//! Cada pestaña local o WSL recibe en su entorno el canal de la ventana y un
//! token propio. El CLI `axf` ([`client`]) envía una petición por conexión y
//! la ventana ([`server`]) la atiende en el hilo de UI. El token identifica a
//! la pestaña que llama y caduca al cerrarla o reiniciarla.
//!
//! Nunca se registran tokens, comandos, prompts ni texto de terminales.

pub mod client;
pub mod protocol;
pub mod server;

pub use client::{CallError, ControlClient};
pub use protocol::{
    AgentInfo, AgentKindInfo, AgentStatus, Answer, Call, ErrorCode, Failure, Key, NewAgent,
    NewTerminal, ProjectInfo, StatusInfo, TerminalInfo, TerminalState, project_id, tab_id,
};
pub use server::{ControlRequest, ControlServer};

/// `1` en toda terminal que puede controlar Axfterm.
pub const ENV_FLAG: &str = "AXFTERM_ENV";
/// Pestaña propia (`t12`).
pub const TAB_ENV: &str = "AXFTERM_TAB_ID";
/// Proyecto propio (`p3`).
pub const PROJECT_ENV: &str = "AXFTERM_PROJECT_ID";
/// Nombre del canal de la ventana.
pub const ENDPOINT_ENV: &str = "AXFTERM_CONTROL_ENDPOINT";
/// Token de la pestaña.
pub const TOKEN_ENV: &str = "AXFTERM_CONTROL_TOKEN";
/// Ruta de `axf.exe`.
pub const CLI_ENV: &str = "AXFTERM_CLI";

/// Todas las variables de control: se quitan de las pestañas que no las
/// reciben, por si Axfterm se lanzó desde otra Axfterm.
pub const ALL_ENV: [&str; 6] = [
    ENV_FLAG,
    TAB_ENV,
    PROJECT_ENV,
    ENDPOINT_ENV,
    TOKEN_ENV,
    CLI_ENV,
];
