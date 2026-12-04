//! Detección local de agentes de IA y su máquina de estados. Sin GPUI ni
//! dependencias internas.
//!
//! - `registry`: tabla de [`AgentSpec`] (integrados + del usuario).
//! - `process`: escáner `sysinfo` y matcher puro sobre el árbol de procesos.
//! - `session`/`state`: sesiones runtime, estados y transiciones.
//! - `reconcile`: función pura que aplica escaneos y señales a una pestaña.
//! - `title`: clasificación del título de la ventana con pistas por agente.
//! - `aggregate`: resumen de varias sesiones para la UI.
//! - `quota`: cuota de la suscripción leída de los ficheros locales del CLI.
//!
//! El parser OSC 7501 vive en el motor de terminal; la app traduce sus
//! reportes a [`AgentReport`]. El estado nunca se serializa en la sesión.

mod aggregate;
mod kind;
mod process;
mod quota;
mod reconcile;
mod registry;
mod report;
mod session;
mod session_files;
mod state;
mod title;

pub use aggregate::{AgentAggregate, aggregate};
pub use kind::AgentKind;
pub use process::{DetectedAgent, ProcessInfo, ProcessScanner, ProcessSnapshot, ProcessTree};
pub use quota::{Quota, QuotaPaths, has_quota_source, read_quota};
pub use reconcile::{
    AgentSignal, ProcessObservation, ReconcileInput, ReconcileOutcome, ShellStatus, acknowledge,
    reconcile,
};
pub use registry::{
    AgentRegistry, AgentSpec, CustomAgentSpec, DEFAULT_AGENT_ICON, SessionIdFormat, SettleQuirks,
};
pub use report::AgentReport;
pub use session::{AgentSession, AgentSessionId, ReportedSession};
pub use session_files::{SessionLookup, SessionRoots, find_sessions, has_session_files};
pub use state::{AgentState, AgentTransition, AttentionKind};
pub use title::{TitleMatch, TitleRule, TitleSignal, classify_title, identifies_title};
