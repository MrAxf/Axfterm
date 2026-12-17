//! Mensajes del canal: una línea JSON por petición y otra por respuesta.

use std::io::{self, BufRead, Read as _, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Versión del protocolo.
pub const VERSION: u32 = 1;
/// Tamaño máximo de una línea.
pub const MAX_LINE_BYTES: u64 = 1024 * 1024;

/// Petición del cliente.
#[derive(Serialize, Deserialize)]
pub struct Request {
    /// Versión del protocolo.
    pub v: u32,
    /// Token de la pestaña que llama.
    pub token: String,
    /// Qué se pide.
    pub call: Call,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Ni el token ni el contenido (comandos, prompts) se imprimen.
        formatter
            .debug_struct("Request")
            .field("v", &self.v)
            .finish_non_exhaustive()
    }
}

/// Operaciones. Los ids de terminal son `t12`; un proyecto se nombra por id
/// (`p3`), nombre exacto o ruta, y por defecto es el de quien llama.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Call {
    /// Versión, proyecto y terminal de quien llama.
    Status,
    /// Proyectos de la barra lateral.
    ProjectList,
    /// Terminales, de todos los proyectos o de uno.
    TerminalList {
        /// Proyecto.
        project: Option<String>,
    },
    /// Una terminal; `None` es la de quien llama.
    TerminalGet {
        /// Terminal.
        id: Option<String>,
    },
    /// Enfoca una terminal.
    TerminalOpen {
        /// Terminal.
        id: String,
    },
    /// Crea una terminal.
    TerminalNew(NewTerminal),
    /// Escribe una línea y pulsa Enter.
    TerminalRun {
        /// Terminal.
        id: String,
        /// Línea.
        command: String,
    },
    /// Escribe texto y pulsa teclas, en ese orden, sin Enter implícito.
    TerminalSend {
        /// Terminal.
        id: String,
        /// Texto.
        text: Option<String>,
        /// Teclas.
        keys: Vec<Key>,
    },
    /// Texto de una terminal.
    TerminalRead {
        /// Terminal; `None` es la de quien llama.
        id: Option<String>,
        /// Últimas líneas del historial; `None` es la pantalla visible.
        lines: Option<usize>,
    },
    /// Cierra una terminal.
    TerminalClose {
        /// Terminal.
        id: String,
        /// Cerrar aunque haya algo en marcha o sea la de quien llama.
        force: bool,
    },
    /// Agentes que se pueden lanzar.
    AgentKinds,
    /// Crea una terminal con un agente.
    AgentStart(NewAgent),
    /// Envía un prompt a un agente vivo.
    AgentPrompt {
        /// Terminal del agente.
        id: String,
        /// Prompt.
        text: String,
    },
}

/// Terminal nueva.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTerminal {
    /// Proyecto.
    pub project: Option<String>,
    /// Perfil por id o nombre; por defecto, el del proyecto.
    pub profile: Option<String>,
    /// Directorio inicial; por defecto, la raíz del proyecto.
    pub cwd: Option<String>,
    /// Nombre de la pestaña.
    pub title: Option<String>,
    /// Comando que se ejecuta al arrancar.
    pub run: Option<String>,
    /// Traerla al frente.
    pub focus: bool,
}

/// Agente nuevo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAgent {
    /// Id del agente (`claude-code`) o su binario (`claude`).
    pub kind: String,
    /// Proyecto.
    pub project: Option<String>,
    /// Directorio inicial.
    pub cwd: Option<String>,
    /// Nombre de la pestaña.
    pub title: Option<String>,
    /// Primer prompt.
    pub prompt: Option<String>,
    /// Traerlo al frente.
    pub focus: bool,
}

/// Teclas que admite `terminal send`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Key {
    /// Enter.
    Enter,
    /// Escape.
    Esc,
    /// Tabulador.
    Tab,
    /// Mayús+Tab.
    ShiftTab,
    /// Espacio.
    Space,
    /// Retroceso.
    Backspace,
    /// Suprimir.
    Delete,
    /// Flecha arriba.
    Up,
    /// Flecha abajo.
    Down,
    /// Flecha izquierda.
    Left,
    /// Flecha derecha.
    Right,
    /// Inicio.
    Home,
    /// Fin.
    End,
    /// Página arriba.
    PageUp,
    /// Página abajo.
    PageDown,
    /// Ctrl+C.
    CtrlC,
    /// Ctrl+D.
    CtrlD,
    /// Ctrl+L.
    CtrlL,
    /// Ctrl+U.
    CtrlU,
    /// Ctrl+Z.
    CtrlZ,
}

impl Key {
    /// Bytes para el PTY. `app_cursor` es el modo de flechas de aplicación.
    pub fn bytes(self, app_cursor: bool) -> &'static [u8] {
        match self {
            Self::Enter => b"\r",
            Self::Esc => b"\x1b",
            Self::Tab => b"\t",
            Self::ShiftTab => b"\x1b[Z",
            Self::Space => b" ",
            Self::Backspace => b"\x7f",
            Self::Delete => b"\x1b[3~",
            Self::Up if app_cursor => b"\x1bOA",
            Self::Down if app_cursor => b"\x1bOB",
            Self::Right if app_cursor => b"\x1bOC",
            Self::Left if app_cursor => b"\x1bOD",
            Self::Home if app_cursor => b"\x1bOH",
            Self::End if app_cursor => b"\x1bOF",
            Self::Up => b"\x1b[A",
            Self::Down => b"\x1b[B",
            Self::Right => b"\x1b[C",
            Self::Left => b"\x1b[D",
            Self::Home => b"\x1b[H",
            Self::End => b"\x1b[F",
            Self::PageUp => b"\x1b[5~",
            Self::PageDown => b"\x1b[6~",
            Self::CtrlC => b"\x03",
            Self::CtrlD => b"\x04",
            Self::CtrlL => b"\x0c",
            Self::CtrlU => b"\x15",
            Self::CtrlZ => b"\x1a",
        }
    }
}

/// Respuesta del servidor.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    /// Resultado.
    Ok(Answer),
    /// Fallo.
    Error(Failure),
}

/// Resultado de una operación.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Hecho, sin datos.
    Done,
    /// [`Call::Status`].
    Status(StatusInfo),
    /// [`Call::ProjectList`].
    Projects(Vec<ProjectInfo>),
    /// [`Call::TerminalList`].
    Terminals(Vec<TerminalInfo>),
    /// Terminal consultada, creada o afectada.
    Terminal(Box<TerminalInfo>),
    /// [`Call::TerminalRead`].
    Text(String),
    /// [`Call::AgentKinds`].
    Kinds(Vec<AgentKindInfo>),
}

/// Quién llama y a qué ventana.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusInfo {
    /// Versión de Axfterm.
    pub version: String,
    /// Terminal de quien llama.
    pub terminal: String,
    /// Proyecto de quien llama.
    pub project: String,
    /// Nombre de ese proyecto.
    pub project_name: String,
}

/// Proyecto.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    /// Id (`p3`).
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// `local`, `wsl:<distro>` o `ssh:<perfil>`.
    pub host: String,
    /// Carpeta raíz en el dialecto del host.
    pub root: String,
    /// Es el que se ve en la ventana.
    pub current: bool,
    /// Número de terminales.
    pub terminals: usize,
    /// Terminales con un agente vivo.
    pub agents: usize,
}

/// Situación del proceso de una terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalState {
    /// Restaurada y aún sin arrancar.
    NotStarted,
    /// Leyendo su historial antes de arrancar.
    Starting,
    /// En marcha.
    Running,
    /// El proceso terminó.
    Exited,
    /// No pudo arrancar.
    Failed,
}

/// Terminal (una pestaña).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalInfo {
    /// Id (`t12`).
    pub id: String,
    /// Id del proyecto.
    pub project: String,
    /// Nombre del proyecto.
    pub project_name: String,
    /// Título visible.
    pub title: String,
    /// Id del perfil.
    pub profile: String,
    /// Último directorio conocido.
    pub cwd: Option<String>,
    /// Situación.
    pub state: TerminalState,
    /// Código de salida, si terminó.
    pub exit_code: Option<u32>,
    /// Motivo, si no pudo arrancar.
    pub error: Option<String>,
    /// La shell ejecuta algún programa. `None` si no se puede saber (WSL,
    /// SSH).
    pub busy: Option<bool>,
    /// Es la que tiene el foco de la ventana.
    pub focused: bool,
    /// Es la de quien llama.
    pub own: bool,
    /// Milisegundos desde la última salida.
    pub quiet_ms: Option<u64>,
    /// Escaneos de procesos hechos: `busy` y el agente se refrescan con cada
    /// uno.
    pub scan: u64,
    /// Agente detectado.
    pub agent: Option<AgentInfo>,
}

/// Estado de un agente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    /// Vivo, a la espera de un prompt.
    Idle,
    /// Trabajando.
    Working,
    /// Pide algo al usuario.
    Attention,
    /// Terminó el turno y nadie lo ha visto aún.
    Finished,
    /// Falló.
    Error,
    /// El proceso terminó.
    Stopped,
}

/// Agente de una terminal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Id (`claude-code`).
    pub kind: String,
    /// Nombre visible.
    pub label: String,
    /// Estado.
    pub state: AgentStatus,
    /// `permission`, `question` o `auth`.
    pub attention: Option<String>,
    /// Detalle de una línea.
    pub message: Option<String>,
    /// Progreso 0–100.
    pub progress: Option<u8>,
}

/// Agente que se puede lanzar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentKindInfo {
    /// Id.
    pub id: String,
    /// Nombre visible.
    pub label: String,
    /// Comando base.
    pub command: String,
}

/// Motivo de un fallo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Petición mal formada o de otra versión.
    InvalidRequest,
    /// Token desconocido o caducado.
    Unauthorized,
    /// El proyecto no existe.
    UnknownProject,
    /// Varios proyectos se llaman igual.
    AmbiguousProject,
    /// La terminal no existe.
    UnknownTerminal,
    /// El perfil no existe.
    UnknownProfile,
    /// El agente no existe.
    UnknownAgent,
    /// La terminal no tiene un agente vivo.
    NoAgent,
    /// La terminal no está en marcha.
    NotRunning,
    /// No se pudo crear la terminal.
    CreateFailed,
    /// Hay algo en marcha: hace falta `--force`.
    Busy,
    /// Es la terminal de quien llama.
    OwnTerminal,
    /// El agente pide algo al usuario: no se le escribe.
    AgentBlocked,
    /// El agente no mostró el prompt: no se envió.
    PromptNotAccepted,
    /// El agente no empezó a trabajar tras el prompt.
    AgentStalled,
    /// Tiempo agotado.
    Timeout,
    /// La ventana no pudo atender la petición.
    Unavailable,
}

/// Fallo de una operación.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    /// Motivo.
    pub code: ErrorCode,
    /// Explicación.
    pub message: String,
    /// Terminal afectada, si la operación llegó a crearla.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    /// Pantalla en el momento del fallo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

impl Failure {
    /// Fallo con su explicación.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            terminal: None,
            screen: None,
        }
    }
}

/// Id público de una terminal.
pub fn tab_id(tab: u64) -> String {
    format!("t{tab}")
}

/// Id público de un proyecto.
pub fn project_id(project: u64) -> String {
    format!("p{project}")
}

/// Valor de un id público con su prefijo (`t` o `p`).
pub fn parse_id(prefix: char, text: &str) -> Option<u64> {
    let digits = text.trim().strip_prefix(prefix)?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Escribe un mensaje como una línea.
pub fn write_line(writer: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut buffer = serde_json::to_vec(message)?;
    buffer.push(b'\n');
    if buffer.len() as u64 > MAX_LINE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "mensaje demasiado grande (máximo 1 MiB)",
        ));
    }
    writer.write_all(&buffer)?;
    writer.flush()
}

/// Lee una línea acotada y la interpreta.
pub fn read_line<T: DeserializeOwned>(reader: &mut impl BufRead) -> io::Result<T> {
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(MAX_LINE_BYTES)
        .read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "mensaje truncado o demasiado grande",
        ));
    }
    Ok(serde_json::from_slice(&line)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip_as_single_lines() {
        let calls = [
            Call::Status,
            Call::TerminalSend {
                id: "t1".into(),
                text: Some("a\nb".into()),
                keys: vec![Key::CtrlC, Key::Enter],
            },
            Call::AgentStart(NewAgent {
                kind: "claude-code".into(),
                prompt: Some("línea 1\nlínea 2".into()),
                ..NewAgent::default()
            }),
        ];
        for call in calls {
            let mut wire = Vec::new();
            let request = Request {
                v: VERSION,
                token: "secreto".into(),
                call: call.clone(),
            };
            assert!(!format!("{request:?}").contains("secreto"));
            write_line(&mut wire, &request).expect("escribe");
            assert_eq!(wire.iter().filter(|byte| **byte == b'\n').count(), 1);
            let read: Request = read_line(&mut wire.as_slice()).expect("lee");
            assert_eq!(read.call, call);
        }
    }

    #[test]
    fn replies_round_trip() {
        for reply in [
            Reply::Ok(Answer::Done),
            Reply::Ok(Answer::Text("hola\n".into())),
            Reply::Error(Failure::new(ErrorCode::Busy, "ocupada")),
        ] {
            let mut wire = Vec::new();
            write_line(&mut wire, &reply).expect("escribe");
            let read: Reply = read_line(&mut wire.as_slice()).expect("lee");
            assert_eq!(format!("{read:?}"), format!("{reply:?}"));
        }
    }

    #[test]
    fn truncated_or_oversized_lines_are_rejected() {
        assert!(read_line::<Reply>(&mut &b"{\"ok\":\"done\"}"[..]).is_err());
        let huge = format!("{}\n", "x".repeat(MAX_LINE_BYTES as usize + 10));
        assert!(read_line::<Reply>(&mut huge.as_bytes()).is_err());
        assert!(write_line(&mut Vec::new(), &huge).is_err());
    }

    #[test]
    fn ids_need_their_prefix() {
        assert_eq!(parse_id('t', &tab_id(12)), Some(12));
        assert_eq!(parse_id('p', &project_id(3)), Some(3));
        for bad in ["12", "p12", "t", "t-1", "t+1", "tx"] {
            assert_eq!(parse_id('t', bad), None, "{bad}");
        }
    }
}
