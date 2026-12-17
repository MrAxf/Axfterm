//! Cuándo termina una espera. Puro: recibe lecturas del estado y el tiempo
//! transcurrido; el sondeo está en `run`.

use std::time::Duration;

use axf_control::{AgentStatus, TerminalInfo, TerminalState};

/// Margen para que aparezca un agente recién lanzado.
const APPEAR: Duration = Duration::from_secs(30);
/// Margen para que un agente empiece a trabajar tras un prompt.
const ACTIVITY: Duration = Duration::from_secs(10);
/// Un `idle` debe durar: entre dos herramientas hay pausas, y el estado se
/// refresca con cada escaneo.
const IDLE_STABLE: Duration = Duration::from_millis(3000);
/// El resto de estados los da una señal explícita.
const STABLE: Duration = Duration::from_millis(500);
/// Silencio que cuenta como reposo si se ven los procesos.
const QUIET_MS: u64 = 1000;
/// Silencio que cuenta como reposo si no se ven (WSL).
const QUIET_BLIND_MS: u64 = 3000;

/// Resultado de una lectura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Seguir esperando.
    Wait,
    /// Terminó.
    Done,
    /// El agente no empezó a trabajar.
    Stalled,
    /// No hay agente.
    NoAgent,
}

/// Espera de un agente.
#[derive(Debug)]
pub(crate) struct AgentWait {
    until: Vec<AgentStatus>,
    /// Tras un prompt: aún no se le ha visto trabajar.
    needs_activity: bool,
    /// Se le ha visto alguna vez.
    seen: bool,
    /// Estado actual y desde cuándo.
    current: Option<(AgentStatus, Duration)>,
}

impl AgentWait {
    /// Espera cualquiera de `until` (vacío: todos menos `working`).
    pub(crate) fn new(until: Vec<AgentStatus>, after_prompt: bool) -> Self {
        let until = if until.is_empty() {
            vec![
                AgentStatus::Idle,
                AgentStatus::Finished,
                AgentStatus::Attention,
                AgentStatus::Error,
                AgentStatus::Stopped,
            ]
        } else {
            until
        };
        Self {
            until,
            needs_activity: after_prompt,
            seen: false,
            current: None,
        }
    }

    /// Anota el estado leído a los `at` de empezar.
    pub(crate) fn step(&mut self, status: Option<AgentStatus>, at: Duration) -> Step {
        let Some(status) = status else {
            self.current = None;
            return match self.seen {
                // Salió y la pestaña volvió a su shell.
                true if self.until.contains(&AgentStatus::Stopped) => Step::Done,
                false if at < APPEAR => Step::Wait,
                _ => Step::NoAgent,
            };
        };
        self.seen = true;
        let since = match self.current {
            Some((current, since)) if current == status => since,
            _ => {
                self.current = Some((status, at));
                at
            }
        };
        if self.needs_activity {
            match status {
                AgentStatus::Working | AgentStatus::Attention | AgentStatus::Stopped => {
                    self.needs_activity = false;
                }
                _ if at >= ACTIVITY => return Step::Stalled,
                _ => return Step::Wait,
            }
        }
        let stable = if status == AgentStatus::Idle {
            IDLE_STABLE
        } else {
            STABLE
        };
        if self.until.contains(&status) && at.saturating_sub(since) >= stable {
            Step::Done
        } else {
            Step::Wait
        }
    }
}

/// `true` si la terminal está en reposo. `first_scan` es el contador de
/// escaneos de la primera lectura: `busy` no es fiable hasta dos después.
pub(crate) fn terminal_idle(info: &TerminalInfo, first_scan: u64) -> bool {
    match info.state {
        TerminalState::Exited | TerminalState::Failed => return true,
        TerminalState::NotStarted | TerminalState::Starting => return false,
        TerminalState::Running => {}
    }
    let Some(quiet) = info.quiet_ms else {
        return false;
    };
    match info.busy {
        Some(busy) => !busy && quiet >= QUIET_MS && info.scan >= first_scan + 2,
        None => quiet >= QUIET_BLIND_MS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentStatus::{Attention, Finished, Idle, Stopped, Working};

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn after_a_prompt_the_old_idle_does_not_count() {
        let mut wait = AgentWait::new(Vec::new(), true);
        for (at, status) in [
            (0, Idle),
            (4000, Idle),
            (4250, Working),
            (9000, Idle),
            (9250, Working),
            (12_000, Finished),
        ] {
            assert_eq!(wait.step(Some(status), ms(at)), Step::Wait, "{at}");
        }
        assert_eq!(wait.step(Some(Finished), ms(12_500)), Step::Done);
    }

    #[test]
    fn a_silent_agent_is_stalled() {
        let mut wait = AgentWait::new(Vec::new(), true);
        assert_eq!(wait.step(Some(Finished), ms(0)), Step::Wait);
        assert_eq!(wait.step(Some(Finished), ms(10_000)), Step::Stalled);
    }

    #[test]
    fn missing_agents() {
        let mut wait = AgentWait::new(Vec::new(), false);
        assert_eq!(wait.step(None, ms(0)), Step::Wait);
        assert_eq!(wait.step(None, ms(30_000)), Step::NoAgent);
        let mut wait = AgentWait::new(Vec::new(), false);
        assert_eq!(wait.step(Some(Working), ms(0)), Step::Wait);
        assert_eq!(wait.step(None, ms(1000)), Step::Done, "salió");
        let mut wait = AgentWait::new(vec![Attention], false);
        assert_eq!(wait.step(Some(Stopped), ms(0)), Step::Wait);
        assert_eq!(wait.step(None, ms(1000)), Step::NoAgent);
    }

    #[test]
    fn idle_terminal_needs_fresh_scans_and_silence() {
        let mut info = TerminalInfo {
            id: "t1".into(),
            project: "p1".into(),
            project_name: "web".into(),
            title: "pwsh".into(),
            profile: "pwsh".into(),
            cwd: None,
            state: TerminalState::Running,
            exit_code: None,
            error: None,
            busy: Some(false),
            focused: false,
            own: false,
            quiet_ms: Some(1500),
            scan: 6,
            agent: None,
        };
        assert!(!terminal_idle(&info, 5));
        assert!(terminal_idle(&info, 4));
        info.busy = Some(true);
        assert!(!terminal_idle(&info, 0));
        info.busy = None;
        assert!(!terminal_idle(&info, 0));
        info.quiet_ms = Some(3000);
        assert!(terminal_idle(&info, 6));
        info.state = TerminalState::Exited;
        info.quiet_ms = None;
        assert!(terminal_idle(&info, 6));
    }
}
