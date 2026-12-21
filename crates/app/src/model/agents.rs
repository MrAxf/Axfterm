//! Detección de agentes: escaneo de procesos en segundo plano y reconciliación
//! con las señales de cada terminal.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axf_agents::{
    AgentRegistry, AgentReport, AgentSession, AgentSessionId, AgentSignal, AgentState,
    AttentionKind, CustomAgentSpec, ProcessObservation, ProcessScanner, ProcessSnapshot,
    ReconcileInput, SessionIdFormat, ShellStatus, acknowledge, aggregate, reconcile,
};
use axf_config::Config;
use axf_core::{ProgramState, ProgramStatus};
use axf_ui::gpui::Context;
use axf_workspace::TabId;

use super::{AppModel, Notice, NoticeAgent, NoticeTone};
use crate::sidebar::rows::AgentBadge;

/// Ventana en la que una salida cuenta como actividad reciente.
pub(super) const RECENT_OUTPUT: Duration = Duration::from_secs(2);

/// Estado de agentes por pestaña (runtime: no se persiste).
#[derive(Debug)]
pub(crate) struct AgentHost {
    registry: AgentRegistry,
    sessions: HashMap<TabId, Vec<AgentSession>>,
    next_id: AgentSessionId,
    enabled: bool,
    notify: bool,
    interval_ms: Arc<AtomicU64>,
    /// Studio: estados sembrados a mano; la detección real no los toca.
    frozen: bool,
}

impl AgentHost {
    pub(super) fn new(config: &Config) -> Self {
        Self {
            registry: registry_from(config),
            sessions: HashMap::new(),
            next_id: 1,
            enabled: config.agents.enabled,
            notify: config.agents.notify_on_attention,
            interval_ms: Arc::new(AtomicU64::new(config.agents.scan_interval_ms)),
            frozen: false,
        }
    }

    /// Studio: siembra sesiones sintéticas y congela la detección.
    #[cfg(feature = "studio")]
    pub(super) fn seed(&mut self, agents: &[crate::studio::SeededAgent]) {
        self.frozen = true;
        for agent in agents {
            let Some(spec) = self.registry.lookup(agent.binary).cloned() else {
                continue;
            };
            let started = crate::studio::started_at(agent.age);
            let mut session = AgentSession::new(self.next_id, spec, 0, started);
            self.next_id += 1;
            session.state = agent.state;
            session.attention = agent.attention;
            session.message = agent.message.map(str::to_owned);
            session.progress = agent.progress;
            session.reported = true;
            self.sessions.entry(agent.tab).or_default().push(session);
        }
    }

    /// Aplica una config recargada (registro, intervalo, avisos).
    pub(super) fn reconfigure(&mut self, config: &Config) {
        self.registry = registry_from(config);
        self.enabled = config.agents.enabled;
        self.notify = config.agents.notify_on_attention;
        self.interval_ms
            .store(config.agents.scan_interval_ms, Ordering::Relaxed);
    }

    /// Olvida las sesiones de una pestaña cerrada o reiniciada.
    pub(super) fn forget(&mut self, tab: TabId) {
        self.sessions.remove(&tab);
    }

    /// Sesiones de una pestaña.
    pub(crate) fn sessions(&self, tab: TabId) -> &[AgentSession] {
        self.sessions.get(&tab).map_or(&[], Vec::as_slice)
    }

    /// Agente dominante de una pestaña, listo para pintar.
    pub(crate) fn badge(&self, tab: TabId) -> Option<AgentBadge> {
        let sessions = self.sessions(tab);
        let aggregate = aggregate(sessions)?;
        let spec = &aggregate.dominant.spec;
        Some(AgentBadge {
            label: spec.label.clone(),
            icon: spec.icon.clone(),
            state: aggregate.state,
            message: aggregate.dominant.message.clone().or_else(|| {
                aggregate
                    .dominant
                    .attention
                    .map(|kind| format!("Pide {}", kind.label()))
            }),
            count: aggregate.total,
            attention: aggregate.dominant.attention,
            progress: aggregate.dominant.progress,
            started_at: aggregate.dominant.started_at,
            last_activity: aggregate.dominant.last_activity,
        })
    }

    /// Registro de agentes vigente (integrados + los de la config).
    pub(crate) fn registry(&self) -> &AgentRegistry {
        &self.registry
    }

    /// Estado dominante de una pestaña.
    pub(crate) fn state(&self, tab: TabId) -> Option<AgentState> {
        aggregate(self.sessions(tab)).map(|aggregate| aggregate.state)
    }
}

fn registry_from(config: &Config) -> AgentRegistry {
    let custom = config
        .agents
        .custom
        .iter()
        .map(|agent| CustomAgentSpec {
            id: agent.id.clone(),
            label: Some(agent.label.clone()).filter(|label| !label.is_empty()),
            icon: agent.icon.clone(),
            command: agent.command.clone(),
            binaries: agent.binaries.clone(),
            script_markers: agent.script_markers.clone(),
            resume_args: agent.resume_args.clone(),
            resume_session_args: agent.resume_session_args.clone(),
            session_id: if agent.resume_session_args.is_empty() {
                SessionIdFormat::None
            } else {
                SessionIdFormat::Token
            },
            ..CustomAgentSpec::default()
        })
        .collect();
    AgentRegistry::new(custom)
}

/// Aviso de una sesión que entra en `state`: qué pide o cómo terminó.
fn agent_notice(session: &AgentSession, state: AgentState) -> Notice {
    let label = &session.spec.label;
    let (tone, text) = match state {
        AgentState::NeedsAttention => (
            NoticeTone::Attention,
            match session.attention {
                Some(AttentionKind::Permission) => format!("{label} pide permiso"),
                Some(AttentionKind::Question) => format!("{label} te pregunta"),
                Some(AttentionKind::Auth) => format!("{label} pide autenticación"),
                None => format!("{label} necesita atención"),
            },
        ),
        AgentState::Error => (NoticeTone::Error, format!("{label} terminó con error")),
        _ => (NoticeTone::Success, format!("{label} terminó")),
    };
    Notice::new(tone, text)
        .detail(session.message.clone())
        .agent(NoticeAgent {
            icon: session.spec.icon.clone(),
            state,
        })
}

/// Traduce un reporte OSC 7501 del motor al tipo del crate de agentes.
pub(super) fn report_from_status(status: &ProgramStatus) -> Option<AgentReport> {
    let state = match status.state {
        ProgramState::Clear => return Some(with_app(AgentReport::clear(), status)),
        ProgramState::Idle => AgentState::Idle,
        ProgramState::Working => AgentState::Working,
        ProgramState::Blocked => AgentState::NeedsAttention,
        ProgramState::Done => AgentState::Finished,
        ProgramState::Error => AgentState::Error,
    };
    let mut report = AgentReport::new(state);
    report.attention = status
        .kind
        .as_deref()
        .and_then(AttentionKind::from_protocol);
    report.progress = status.progress;
    report.title = status.title.clone();
    report.message = status.message.clone();
    report.id = status.id.clone();
    Some(with_app(report, status))
}

fn with_app(report: AgentReport, status: &ProgramStatus) -> AgentReport {
    match &status.app {
        Some(app) => report.with_app(app.clone()),
        None => report,
    }
}

impl AppModel {
    /// Arranca el hilo de escaneo y la tarea que consume sus resultados.
    pub(super) fn start_agent_scanner(&mut self, cx: &mut Context<'_, Self>) {
        let (sender, receiver) = async_channel::bounded::<ProcessSnapshot>(1);
        let interval = Arc::clone(&self.agents.interval_ms);
        let spawned = std::thread::Builder::new()
            .name("axf-agent-scan".into())
            .spawn(move || {
                let mut scanner = ProcessScanner::new();
                loop {
                    let snapshot = scanner.scan();
                    if sender.send_blocking(snapshot).is_err() {
                        break;
                    }
                    let wait = interval.load(Ordering::Relaxed).max(250);
                    std::thread::sleep(Duration::from_millis(wait));
                }
            });
        if let Err(error) = spawned {
            self.notify_warning(
                format!("No se pudo iniciar la detección de agentes: {error}"),
                cx,
            );
            return;
        }
        cx.spawn(async move |this, cx| {
            while let Ok(snapshot) = receiver.recv().await {
                if this
                    .update(cx, |model, cx| model.apply_scan(&snapshot, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_scan(&mut self, snapshot: &ProcessSnapshot, cx: &mut Context<'_, Self>) {
        let tree = snapshot.tree();
        let tabs = self.tab_pids(cx);
        // Independiente de la detección de agentes: el cierre lo consulta.
        self.busy_tabs = tabs
            .iter()
            .filter(|(_, pid, _)| pid.is_some_and(|pid| tree.has_children(pid)))
            .map(|(tab, _, _)| *tab)
            .collect();
        self.control.note_scan();
        self.observe_container_cli(&tree, &tabs);
        self.observe_processes(snapshot, &tabs);
        if !self.agents.enabled || self.agents.frozen {
            return;
        }
        let now = SystemTime::now();
        let mut changed = false;
        for (tab, pid, recent_output) in tabs {
            let detected = pid
                .map(|pid| tree.agents_for(pid, &self.agents.registry))
                .unwrap_or_default();
            let observation = ProcessObservation {
                agents: &detected,
                recent_output,
            };
            changed |=
                self.reconcile_tab(tab, ShellStatus::Running, Some(observation), &[], now, cx);
        }
        let live: Vec<TabId> = self.workspace.tabs().map(|(tab, _)| tab).collect();
        self.agents.sessions.retain(|tab, _| live.contains(tab));
        self.track_agents(cx);
        if changed {
            cx.notify();
        }
    }

    /// Reconciliación de una pestaña; avisa de transiciones relevantes.
    pub(super) fn reconcile_tab(
        &mut self,
        tab: TabId,
        shell: ShellStatus,
        scan: Option<ProcessObservation<'_>>,
        signals: &[AgentSignal],
        now: SystemTime,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.agents.enabled || self.agents.frozen {
            return false;
        }
        let host = &mut self.agents;
        let notify = host.notify;
        let sessions = host.sessions.entry(tab).or_default();
        let outcome = reconcile(
            &host.registry,
            sessions,
            ReconcileInput {
                shell,
                scan,
                signals,
            },
            &mut host.next_id,
            now,
        );
        let focused = self.workspace.focused().tab == Some(tab);
        if focused {
            // La pestaña está a la vista: la alerta ya se ve.
            acknowledge(sessions, now);
        }
        if sessions.is_empty() {
            host.sessions.remove(&tab);
        }
        if notify && !focused {
            let alerts: Vec<Notice> = outcome
                .notifications()
                .filter_map(|(id, transition)| {
                    let session = self.agents.sessions(tab).iter().find(|s| s.id == *id)?;
                    Some(agent_notice(session, transition.to))
                })
                .collect();
            let meta = self.tab_origin(tab);
            for notice in alerts {
                let notice = notice.meta(meta.clone()).tab(Some(tab));
                self.push_notice(notice, cx);
            }
        }
        if focused {
            self.read_tab_notices(tab, cx);
        }
        self.track_agent_git(tab, cx);
        outcome.changed
    }

    /// Origen de un aviso de la pestaña: «proyecto · pestaña».
    pub(super) fn tab_origin(&self, tab: TabId) -> Option<String> {
        let entry = self.workspace.tab(tab)?;
        let project = self
            .workspace
            .project(entry.project_id)
            .map(|project| project.name.clone());
        Some(match project {
            Some(project) => format!("{project} · {}", entry.title),
            None => entry.title.clone(),
        })
    }

    /// Limpia atención/terminado/error de la pestaña enfocada.
    pub(super) fn acknowledge_tab(&mut self, tab: TabId) -> bool {
        if self.agents.frozen {
            return false;
        }
        match self.agents.sessions.get_mut(&tab) {
            Some(sessions) => acknowledge(sessions, SystemTime::now()),
            None => false,
        }
    }

    /// Siguiente pestaña que pide atención (luego error/terminado y, si no
    /// hay alertas, un agente trabajando), en orden de sidebar y empezando
    /// tras la enfocada.
    pub(crate) fn next_attention(&self) -> Option<TabId> {
        let order: Vec<TabId> = self
            .workspace
            .projects()
            .iter()
            .flat_map(|project| self.workspace.tabs_of_project(project.id))
            .collect();
        let start = self
            .workspace
            .focused()
            .tab
            .and_then(|tab| order.iter().position(|id| *id == tab))
            .map_or(0, |index| index + 1);
        let rotated = order[start.min(order.len())..]
            .iter()
            .chain(order[..start.min(order.len())].iter());
        let alerts: Vec<(TabId, u8)> = rotated
            .filter_map(|tab| Some((*tab, self.agents.state(*tab)?)))
            .filter_map(|(tab, state)| Some((tab, attention_rank(state)?)))
            .collect();
        let best = alerts.iter().map(|(_, priority)| *priority).max()?;
        alerts
            .into_iter()
            .find(|(_, priority)| *priority == best)
            .map(|(tab, _)| tab)
    }
}

/// Orden de [`AppModel::next_attention`]: las alertas antes que el trabajo
/// en curso; inactivos y detenidos no cuentan.
fn attention_rank(state: AgentState) -> Option<u8> {
    if state.is_terminal_alert() {
        Some(10 + state.priority())
    } else if state == AgentState::Working {
        Some(state.priority())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_rank_above_working_agents() {
        let working = attention_rank(AgentState::Working);
        assert!(working.is_some());
        for alert in [
            AgentState::NeedsAttention,
            AgentState::Error,
            AgentState::Finished,
        ] {
            assert!(attention_rank(alert) > working, "{alert:?}");
        }
        assert!(attention_rank(AgentState::NeedsAttention) > attention_rank(AgentState::Error));
        assert_eq!(attention_rank(AgentState::Idle), None);
        assert_eq!(attention_rank(AgentState::Stopped), None);
    }

    fn status(state: ProgramState) -> ProgramStatus {
        ProgramStatus {
            state,
            kind: Some("permission".into()),
            progress: None,
            app: Some("claude".into()),
            title: None,
            message: Some("¿Editar main.rs?".into()),
            id: None,
        }
    }

    #[test]
    fn blocked_status_becomes_attention_report() {
        let report = report_from_status(&status(ProgramState::Blocked)).expect("reporte");
        assert_eq!(report.state, AgentState::NeedsAttention);
        assert_eq!(report.attention, Some(AttentionKind::Permission));
        assert_eq!(report.app.as_deref(), Some("claude"));
    }

    #[test]
    fn clear_status_is_a_clear_report() {
        let report = report_from_status(&status(ProgramState::Clear)).expect("reporte");
        assert!(report.clear);
    }
}
