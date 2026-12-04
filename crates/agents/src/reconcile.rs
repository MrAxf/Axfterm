//! Reconciliación pura de las sesiones de una pestaña.
//!
//! La app reúne, por pestaña, los agentes que el matcher encontró bajo el PID
//! raíz del PTY, las señales que el terminal emitió desde el último tick y el
//! estado del shell, y llama a [`reconcile`]. No hay I/O ni relojes: `now` y
//! los ids llegan como argumentos, así que el resultado es determinista.
//!
//! Una pestaña admite varias sesiones, también del mismo agente.

use std::sync::Arc;
use std::time::SystemTime;

use crate::process::DetectedAgent;
use crate::registry::AgentRegistry;
use crate::report::AgentReport;
use crate::session::{AgentSession, AgentSessionId};
use crate::state::{AgentState, AgentTransition};
use crate::title::{classify_title, identifies_title};

/// Señal del terminal dirigida a los agentes de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentSignal {
    /// Reporte OSC 7501 (fuente principal).
    Report(AgentReport),
    /// Notificación de escritorio (OSC 9/777/1337) => `NeedsAttention`.
    Notification {
        /// Texto de la notificación, si lo trae.
        message: Option<String>,
    },
    /// Campana (BEL) => `NeedsAttention` si hay un agente vivo.
    Bell,
    /// Nuevo título de la ventana (OSC 0/2), clasificado con las pistas.
    Title(String),
}

/// Estado del proceso del shell de la pestaña.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellStatus {
    /// El shell sigue vivo.
    Running,
    /// El shell terminó con este resultado.
    Exited {
        /// `true` si el código de salida fue de éxito.
        success: bool,
    },
}

/// Resultado de un escaneo de procesos para una pestaña.
#[derive(Clone, Copy, Debug)]
pub struct ProcessObservation<'a> {
    /// Agentes bajo el PID raíz del PTY (`ProcessTree::agents_for`).
    pub agents: &'a [DetectedAgent],
    /// `true` si el PTY produjo salida desde el escaneo anterior.
    pub recent_output: bool,
}

/// Entrada de una reconciliación.
#[derive(Clone, Copy, Debug)]
pub struct ReconcileInput<'a> {
    /// Estado del shell.
    pub shell: ShellStatus,
    /// Escaneo de procesos, si hubo uno en este tick.
    pub scan: Option<ProcessObservation<'a>>,
    /// Señales del terminal en orden de llegada.
    pub signals: &'a [AgentSignal],
}

/// Resultado de una reconciliación.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReconcileOutcome {
    /// `true` si alguna sesión cambió (hay que repintar).
    pub changed: bool,
    /// Cambios de estado, en orden; los que tienen `notify` merecen aviso.
    pub transitions: Vec<(AgentSessionId, AgentTransition)>,
}

impl ReconcileOutcome {
    /// Transiciones que merecen aviso.
    pub fn notifications(&self) -> impl Iterator<Item = &(AgentSessionId, AgentTransition)> {
        self.transitions
            .iter()
            .filter(|(_, transition)| transition.notify)
    }

    fn record(&mut self, id: AgentSessionId, transition: AgentTransition) {
        if transition.notify || transition.from != transition.to {
            self.transitions.push((id, transition));
        }
    }
}

/// Reconcilia las sesiones de una pestaña con un escaneo y sus señales.
///
/// Orden: escaneo (alta, adopción y baja de procesos; actividad de salida
/// como fallback), señales y, por último, la salida del shell. `next_id`
/// asigna ids a las sesiones nuevas.
pub fn reconcile(
    registry: &AgentRegistry,
    sessions: &mut Vec<AgentSession>,
    input: ReconcileInput<'_>,
    next_id: &mut AgentSessionId,
    now: SystemTime,
) -> ReconcileOutcome {
    let before = sessions.clone();
    let mut outcome = ReconcileOutcome::default();
    if let (ShellStatus::Running, Some(scan)) = (input.shell, input.scan) {
        apply_scan(registry, sessions, scan, next_id, now, &mut outcome);
    }
    for signal in input.signals {
        apply_signal(registry, sessions, signal, next_id, now, &mut outcome);
    }
    if let ShellStatus::Exited { success } = input.shell {
        for session in sessions.iter_mut().filter(|session| session.alive) {
            let transition = session.shell_exited(success, now);
            outcome.record(session.id, transition);
        }
    }
    outcome.changed = before != *sessions;
    outcome
}

/// Limpia atención, terminado y error al enfocar la pestaña y retira las
/// sesiones cuyo proceso ya no existe. Devuelve `true` si algo cambió.
pub fn acknowledge(sessions: &mut Vec<AgentSession>, now: SystemTime) -> bool {
    let mut changed = false;
    for session in sessions.iter_mut() {
        changed |= session.acknowledge(now);
    }
    let count = sessions.len();
    sessions.retain(|session| !session.is_stale_on_focus());
    changed || sessions.len() != count
}

fn apply_scan(
    registry: &AgentRegistry,
    sessions: &mut Vec<AgentSession>,
    scan: ProcessObservation<'_>,
    next_id: &mut AgentSessionId,
    now: SystemTime,
    outcome: &mut ReconcileOutcome,
) {
    // Una config recargada puede cambiar la definición de un agente.
    for session in sessions.iter_mut() {
        if let Some(spec) = registry.get(session.kind())
            && !Arc::ptr_eq(spec, &session.spec)
            && **spec != *session.spec
        {
            session.spec = Arc::clone(spec);
        }
    }

    let mut used = vec![false; scan.agents.len()];
    let mut seen: Vec<AgentSessionId> = Vec::new();
    // 1. Mismo PID y mismo agente: el proceso sigue vivo.
    for session in sessions.iter_mut().filter(|session| session.pid != 0) {
        let found = scan.agents.iter().enumerate().find(|(index, agent)| {
            !used[*index] && agent.pid == session.pid && agent.kind() == session.kind()
        });
        if let Some((index, _)) = found {
            used[index] = true;
            session.alive = true;
            seen.push(session.id);
        }
    }
    // 2. Procesos nuevos: adoptan una sesión conocida solo por OSC del mismo
    //    agente o crean una sesión propia.
    for (index, agent) in scan.agents.iter().enumerate() {
        if used[index] {
            continue;
        }
        let adopted = sessions
            .iter_mut()
            .find(|session| session.pid == 0 && session.kind() == agent.kind());
        if let Some(session) = adopted {
            session.pid = agent.pid;
            session.process_started = agent.start_time;
            session.argv.clone_from(&agent.argv);
            session.cwd.clone_from(&agent.cwd);
            session.alive = true;
            seen.push(session.id);
            continue;
        }
        let id = *next_id;
        *next_id = next_id.wrapping_add(1);
        let mut session = AgentSession::new(id, Arc::clone(&agent.spec), agent.pid, now);
        session.process_started = agent.start_time;
        session.argv.clone_from(&agent.argv);
        session.cwd.clone_from(&agent.cwd);
        if scan.recent_output {
            session.state = AgentState::Working;
        }
        sessions.push(session);
        seen.push(id);
    }
    // 3. Procesos desaparecidos y fallback de actividad para los vivos. Las
    //    sesiones sin PID (WSL) no se dan por terminadas aquí, pero también
    //    reciben el fallback mientras ninguna señal explícita mande.
    for session in sessions.iter_mut() {
        if session.pid == 0 {
            if !session.alive || session.has_explicit_signal() {
                continue;
            }
            let transition = if scan.recent_output {
                session.apply_output_activity(now)
            } else {
                session.apply_quiescence(now)
            };
            outcome.record(session.id, transition);
            continue;
        }
        let transition = if !seen.contains(&session.id) {
            if !session.alive {
                continue;
            }
            session.process_gone(None, now)
        } else if session.has_explicit_signal() {
            continue;
        } else if scan.recent_output {
            session.apply_output_activity(now)
        } else {
            session.apply_quiescence(now)
        };
        outcome.record(session.id, transition);
    }
}

fn apply_signal(
    registry: &AgentRegistry,
    sessions: &mut Vec<AgentSession>,
    signal: &AgentSignal,
    next_id: &mut AgentSessionId,
    now: SystemTime,
    outcome: &mut ReconcileOutcome,
) {
    match signal {
        AgentSignal::Report(report) => {
            apply_report(registry, sessions, report, next_id, now, outcome);
        }
        AgentSignal::Notification { message } => {
            if let Some(session) = most_recent_alive(sessions, |_| true) {
                let transition = session.apply_attention(None, message.clone(), now);
                outcome.record(session.id, transition);
            }
        }
        AgentSignal::Bell => {
            if let Some(session) = most_recent_alive(sessions, |_| true) {
                let transition = session.apply_attention(None, None, now);
                outcome.record(session.id, transition);
            }
        }
        AgentSignal::Title(title) => {
            apply_title(registry, sessions, title, next_id, now, outcome);
        }
    }
}

/// Un título va a la sesión viva más reciente cuyas pistas lo reconocen. Si
/// no hay ninguna y el título identifica a un agente, crea su sesión sin PID
/// (agentes en WSL que `sysinfo` no ve). Un título ajeno cierra las sesiones
/// que solo existían por el título: el shell lo repone al volver al prompt.
fn apply_title(
    registry: &AgentRegistry,
    sessions: &mut Vec<AgentSession>,
    title: &str,
    next_id: &mut AgentSessionId,
    now: SystemTime,
    outcome: &mut ReconcileOutcome,
) {
    let target = most_recent_alive(sessions, |session| {
        !session.reported && classify_title(&session.spec.title_hints, title).is_some()
    });
    if let Some(session) = target {
        let transition = session.apply_title(title, now);
        outcome.record(session.id, transition);
        return;
    }
    let identified = registry
        .specs()
        .iter()
        .find_map(|spec| identifies_title(&spec.title_hints, title).map(|signal| (spec, signal)));
    if let Some((spec, signal)) = identified {
        let id = *next_id;
        *next_id = next_id.wrapping_add(1);
        let mut session = AgentSession::new(id, Arc::clone(spec), 0, now);
        let transition = session.apply_title_signal(signal, now);
        sessions.push(session);
        outcome.record(id, transition);
        return;
    }
    if title.trim().is_empty() {
        return;
    }
    for session in sessions
        .iter_mut()
        .filter(|session| session.alive && session.pid == 0 && !session.reported)
    {
        let transition = session.process_gone(None, now);
        outcome.record(session.id, transition);
    }
}

/// Un reporte va a la sesión del agente que nombra su `app` (la crea si no
/// existe: agentes en WSL que `sysinfo` no ve). Sin `app` reconocible va a la
/// sesión viva más reciente; si no hay ninguna, se ignora.
fn apply_report(
    registry: &AgentRegistry,
    sessions: &mut Vec<AgentSession>,
    report: &AgentReport,
    next_id: &mut AgentSessionId,
    now: SystemTime,
    outcome: &mut ReconcileOutcome,
) {
    let spec = report.app.as_deref().and_then(|app| registry.lookup(app));
    let index = match spec {
        Some(spec) => {
            let existing = index_of_most_recent(sessions, |session| {
                session.alive && session.kind() == &spec.id
            });
            match existing {
                Some(index) => index,
                None => {
                    let id = *next_id;
                    *next_id = next_id.wrapping_add(1);
                    sessions.push(AgentSession::new(id, Arc::clone(spec), 0, now));
                    sessions.len() - 1
                }
            }
        }
        None => match index_of_most_recent(sessions, |session| session.alive) {
            Some(index) => index,
            None => return,
        },
    };
    let Some(session) = sessions.get_mut(index) else {
        return;
    };
    let transition = session.apply_report(report, now);
    outcome.record(session.id, transition);
    // `clear` retira el registro de una sesión que solo existía por OSC.
    if report.clear && session.pid == 0 && session.state == AgentState::Idle {
        sessions.remove(index);
    }
}

fn index_of_most_recent(
    sessions: &[AgentSession],
    filter: impl Fn(&AgentSession) -> bool,
) -> Option<usize> {
    sessions
        .iter()
        .enumerate()
        .filter(|(_, session)| filter(session))
        .max_by_key(|(_, session)| (session.last_activity, session.id))
        .map(|(index, _)| index)
}

fn most_recent_alive(
    sessions: &mut [AgentSession],
    filter: impl Fn(&AgentSession) -> bool,
) -> Option<&mut AgentSession> {
    let index = index_of_most_recent(sessions, |session| session.alive && filter(session))?;
    sessions.get_mut(index)
}

#[cfg(test)]
mod tests;
