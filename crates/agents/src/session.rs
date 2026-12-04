//! Sesión de agente y su máquina de estados.
//!
//! El modelo es runtime-only: no se serializa en `session.json`. Cada proceso
//! detectado (o cada `app` reportada por OSC 7501) es una `AgentSession`; una
//! pestaña puede tener varias. Las peculiaridades de cada agente llegan como
//! datos de su [`AgentSpec`].

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::kind::AgentKind;
use crate::registry::AgentSpec;
use crate::report::AgentReport;
use crate::state::{AgentState, AgentTransition, AttentionKind};
use crate::title::{TitleSignal, classify_title};

/// Identificador runtime de una sesión.
pub type AgentSessionId = u64;

/// Máximo de sesiones OSC recordadas por proceso.
const MAX_OBSERVED_SESSIONS: usize = 16;

/// Sesión reportada por OSC 7501, con el título que muestra su pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportedSession {
    /// Id reanudable de la sesión.
    pub id: String,
    /// Título visible reportado por el agente.
    pub title: Option<String>,
}

/// Una sesión de agente dentro de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSession {
    /// Identificador runtime.
    pub id: AgentSessionId,
    /// Definición del agente (id, icono, reanudación, peculiaridades).
    pub spec: Arc<AgentSpec>,
    /// PID del proceso detectado; `0` mientras solo se conoce por OSC.
    pub pid: u32,
    /// Estado actual.
    pub state: AgentState,
    /// Motivo de la atención.
    pub attention: Option<AttentionKind>,
    /// Detalle de una línea.
    pub message: Option<String>,
    /// Progreso 0–100.
    pub progress: Option<u8>,
    /// Etiqueta reportada por el programa.
    pub title: Option<String>,
    /// `app` reportada por el programa.
    pub app: Option<String>,
    /// Id de sesión reportado por el agente, para reanudarla al reabrir.
    pub external_id: Option<String>,
    /// Sesiones observadas por OSC y su título, para elegir la del terminal.
    pub observed_sessions: Vec<ReportedSession>,
    /// Inicio de la sesión.
    pub started_at: SystemTime,
    /// Arranque real del proceso, si el escáner lo conoce (más fiable que
    /// `started_at`, que es cuándo se detectó).
    pub process_started: Option<SystemTime>,
    /// Línea de comandos del proceso detectado.
    pub argv: Vec<String>,
    /// Directorio de trabajo del proceso detectado.
    pub cwd: Option<String>,
    /// Última actividad o reporte.
    pub last_activity: SystemTime,
    /// `true` si el CLI habló OSC 7501 al menos una vez.
    pub reported: bool,
    /// `true` si el título demostró animarse (trabajo o atención): desde
    /// entonces manda el título y no la actividad de salida. Un título en
    /// reposo no basta, porque el agente puede no animarlo en esta plataforma.
    pub title_animates: bool,
    /// `true` si el proceso apareció en el último escaneo.
    pub alive: bool,
}

impl AgentSession {
    /// Sesión nueva en estado inactivo.
    pub fn new(id: AgentSessionId, spec: Arc<AgentSpec>, pid: u32, now: SystemTime) -> Self {
        Self {
            id,
            spec,
            pid,
            state: AgentState::Idle,
            attention: None,
            message: None,
            progress: None,
            title: None,
            app: None,
            external_id: None,
            observed_sessions: Vec::new(),
            started_at: now,
            process_started: None,
            argv: Vec::new(),
            cwd: None,
            last_activity: now,
            reported: false,
            title_animates: false,
            alive: true,
        }
    }

    /// Id del agente.
    pub fn kind(&self) -> &AgentKind {
        &self.spec.id
    }

    /// `true` si el estado depende de una señal explícita (OSC o título) y no
    /// del fallback de actividad de salida.
    pub fn has_explicit_signal(&self) -> bool {
        self.reported || self.title_animates
    }

    /// Aplica un reporte OSC 7501. El reporte reemplaza el registro completo.
    pub fn apply_report(&mut self, report: &AgentReport, now: SystemTime) -> AgentTransition {
        let from = self.state;
        let was_reported = self.reported;
        self.reported = true;
        self.last_activity = now;
        self.app = report.app.clone();
        self.title = report.title.clone();
        self.remember_session(report);

        let quirks = self.spec.quirks;
        let idle_like = report.clear || report.state == AgentState::Idle;
        // Un `idle`/`clear` posterior conserva el resultado pendiente hasta que
        // el usuario enfoque la pestaña.
        if quirks.report_idle_keeps_finished && from == AgentState::Finished && idle_like {
            self.attention = None;
            self.progress = None;
            self.message = if report.clear {
                None
            } else {
                report.message.clone()
            };
            return AgentTransition::unchanged(from);
        }
        // Se exige que el `Working` viniera de un reporte: el arranque de la
        // TUI produce salida y no debe confundirse con una tarea terminada.
        let settles = quirks.report_idle_finishes_work
            && was_reported
            && from == AgentState::Working
            && idle_like;

        if report.clear {
            self.state = if settles {
                AgentState::Finished
            } else {
                AgentState::Idle
            };
            self.attention = None;
            self.progress = None;
            self.message = None;
            return AgentTransition::new(from, self.state);
        }

        self.state = if settles {
            AgentState::Finished
        } else {
            report.state
        };
        self.attention = (report.state == AgentState::NeedsAttention)
            .then_some(report.attention)
            .flatten();
        self.progress = report.progress.filter(|_| {
            matches!(
                report.state,
                AgentState::Working | AgentState::NeedsAttention
            )
        });
        self.message = report.message.clone();
        if report.state.is_settled() {
            self.progress = None;
        }
        AgentTransition::new(from, self.state)
    }

    /// Guarda el id reanudable y su título. El registro raíz no trae id; se
    /// conserva el último válido. OpenCode comparte la tira de pestañas entre
    /// terminales del mismo directorio, así que también se guarda el título.
    fn remember_session(&mut self, report: &AgentReport) {
        let Some(id) = report
            .id
            .as_deref()
            .map(str::trim)
            .filter(|id| self.spec.is_resumable_session_id(id))
        else {
            return;
        };
        self.external_id = Some(id.to_owned());
        if let Some(known) = self
            .observed_sessions
            .iter_mut()
            .find(|known| known.id == id)
        {
            if report.title.is_some() {
                known.title = report.title.clone();
            }
            return;
        }
        self.observed_sessions.push(ReportedSession {
            id: id.to_owned(),
            title: report.title.clone(),
        });
        if self.observed_sessions.len() > MAX_OBSERVED_SESSIONS {
            self.observed_sessions.remove(0);
        }
    }

    /// Señal de atención sin OSC 7501: notificación de escritorio (OSC
    /// 9/777/1337) o campana.
    pub fn apply_attention(
        &mut self,
        kind: Option<AttentionKind>,
        message: Option<String>,
        now: SystemTime,
    ) -> AgentTransition {
        let from = self.state;
        self.state = AgentState::NeedsAttention;
        self.attention = kind;
        if message.is_some() {
            self.message = message;
        }
        self.progress = None;
        self.last_activity = now;
        AgentTransition::new(from, self.state)
    }

    /// Cambio del título de la ventana (OSC 0/2), clasificado con las pistas
    /// del agente. Un agente que habla OSC 7501 ignora el título.
    pub fn apply_title(&mut self, title: &str, now: SystemTime) -> AgentTransition {
        if self.reported {
            return AgentTransition::unchanged(self.state);
        }
        match classify_title(&self.spec.title_hints, title) {
            Some(signal) => self.apply_title_signal(signal, now),
            None => AgentTransition::unchanged(self.state),
        }
    }

    /// Aplica una señal de título ya clasificada.
    pub fn apply_title_signal(&mut self, signal: TitleSignal, now: SystemTime) -> AgentTransition {
        let from = self.state;
        let animated = self.title_animates;
        if matches!(signal, TitleSignal::Working | TitleSignal::NeedsAttention) {
            self.title_animates = true;
        }
        match signal {
            TitleSignal::NeedsAttention => {
                if from == AgentState::NeedsAttention {
                    return AgentTransition::unchanged(from);
                }
                return self.apply_attention(None, None, now);
            }
            TitleSignal::Working => {
                if from != AgentState::Working {
                    self.state = AgentState::Working;
                    self.attention = None;
                    self.last_activity = now;
                }
            }
            TitleSignal::Idle => match from {
                AgentState::Working => {
                    // Solo un `Working` que vino del título cierra un turno: el
                    // de la actividad de salida puede ser el arranque de la TUI.
                    self.state = if self.spec.quirks.title_idle_finishes_work && animated {
                        AgentState::Finished
                    } else {
                        AgentState::Idle
                    };
                    self.progress = None;
                    self.last_activity = now;
                }
                // Las alertas se mantienen hasta que el usuario las vea.
                AgentState::NeedsAttention | AgentState::Finished | AgentState::Error => {}
                AgentState::Idle | AgentState::Stopped => self.state = AgentState::Idle,
            },
        }
        AgentTransition::new(from, self.state)
    }

    /// Actividad de salida del PTY como señal de trabajo (fallback).
    pub fn apply_output_activity(&mut self, now: SystemTime) -> AgentTransition {
        let from = self.state;
        if matches!(self.state, AgentState::Idle | AgentState::Stopped) {
            self.state = AgentState::Working;
            self.last_activity = now;
        }
        AgentTransition::new(from, self.state)
    }

    /// Quiescencia de la salida (fallback): vuelve a inactivo.
    pub fn apply_quiescence(&mut self, now: SystemTime) -> AgentTransition {
        let from = self.state;
        if self.state == AgentState::Working {
            self.state = AgentState::Idle;
            self.last_activity = now;
        }
        AgentTransition::new(from, self.state)
    }

    /// Cierra la sesión cuando el proceso desaparece.
    ///
    /// `done` y `error` sobreviven; `working` se interpreta como terminado y
    /// `blocked` o `idle` se marcan como detenidos (ADR 0009).
    pub fn process_gone(
        &mut self,
        shell_success: Option<bool>,
        now: SystemTime,
    ) -> AgentTransition {
        let from = self.state;
        self.alive = false;
        self.progress = None;
        self.last_activity = now;
        if from.is_terminal_alert() {
            return AgentTransition::unchanged(from);
        }
        self.state = match (from, shell_success) {
            (_, Some(false)) => AgentState::Error,
            (AgentState::Working, _) => AgentState::Finished,
            _ => AgentState::Stopped,
        };
        self.attention = None;
        AgentTransition::new(from, self.state)
    }

    /// El proceso del shell terminó: cierra los estados en curso con su código.
    pub fn shell_exited(&mut self, success: bool, now: SystemTime) -> AgentTransition {
        let from = self.state;
        self.alive = false;
        if from.is_terminal_alert() {
            return AgentTransition::unchanged(from);
        }
        self.state = if success {
            AgentState::Finished
        } else {
            AgentState::Error
        };
        self.attention = None;
        self.progress = None;
        self.last_activity = now;
        AgentTransition::new(from, self.state)
    }

    /// Limpia atención, terminado y error al enfocar su pestaña.
    pub fn acknowledge(&mut self, now: SystemTime) -> bool {
        if !self.state.is_terminal_alert() {
            return false;
        }
        self.state = AgentState::Idle;
        self.attention = None;
        self.progress = None;
        self.message = None;
        self.last_activity = now;
        true
    }

    /// `true` si la sesión debe retirarse al enfocar (proceso ya inexistente).
    pub fn is_stale_on_focus(&self) -> bool {
        !self.alive && !self.state.is_terminal_alert()
    }

    /// Duración viva hasta `now`.
    pub fn duration(&self, now: SystemTime) -> Duration {
        now.duration_since(self.started_at).unwrap_or_default()
    }

    /// `true` si requiere al usuario.
    pub fn needs_attention(&self) -> bool {
        self.state == AgentState::NeedsAttention
    }

    /// Id de la sesión que corresponde al título visible del terminal.
    ///
    /// OpenCode comparte su tira de pestañas entre terminales del mismo
    /// directorio y reporta todas las sesiones; el título del terminal
    /// distingue la que está en pantalla. Si el título no permite decidir, se
    /// usa la única sesión observada o el último id válido.
    pub fn resume_session_id(&self, terminal_title: Option<&str>) -> Option<&str> {
        let title = terminal_title
            .map(str::trim)
            .filter(|title| !title.is_empty());
        if let Some(title) = title {
            let matches: Vec<&str> = self
                .observed_sessions
                .iter()
                .filter(|known| {
                    known
                        .title
                        .as_deref()
                        .is_some_and(|candidate| title_matches(title, candidate))
                })
                .map(|known| known.id.as_str())
                .collect();
            if let [id] = matches.as_slice() {
                return Some(id);
            }
        }
        if let [only] = self.observed_sessions.as_slice() {
            return Some(only.id.as_str());
        }
        self.external_id.as_deref()
    }

    /// Momento desde el que buscar los ficheros de sesión del agente: el
    /// arranque del proceso o, sin él (agentes en WSL), cuándo se detectó.
    pub fn process_start(&self) -> SystemTime {
        self.process_started.unwrap_or(self.started_at)
    }

    /// Id de sesión que el proceso recibió en su línea de comandos
    /// (`claude --resume <id>`), validado con el formato del agente.
    pub fn argv_session_id(&self) -> Option<String> {
        self.spec.session_from_argv(&self.argv)
    }

    /// Línea para reanudar esta sesión al reabrir la pestaña; `base` es el
    /// override de comando del perfil. `None` si el agente no se reanuda.
    pub fn resume_command(
        &self,
        base: Option<&str>,
        terminal_title: Option<&str>,
    ) -> Option<String> {
        self.spec
            .resume_command(base, self.resume_session_id(terminal_title))
    }
}

fn title_matches(terminal_title: &str, session_title: &str) -> bool {
    let session_title = session_title.trim();
    if session_title.is_empty() {
        return false;
    }
    if terminal_title == session_title {
        return true;
    }
    terminal_title
        .strip_suffix(session_title)
        .is_some_and(|prefix| {
            prefix
                .chars()
                .next_back()
                .is_none_or(|character| !character.is_alphanumeric())
        })
}

#[cfg(test)]
mod tests;
