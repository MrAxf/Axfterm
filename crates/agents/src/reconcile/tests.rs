use std::time::Duration;

use super::*;
use crate::kind::AgentKind;
use crate::process::{ProcessInfo, ProcessSnapshot};
use crate::registry::CustomAgentSpec;

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn detect(registry: &AgentRegistry, processes: Vec<ProcessInfo>) -> Vec<DetectedAgent> {
    ProcessSnapshot::new(processes).agents_for(100, registry)
}

fn shell() -> ProcessInfo {
    ProcessInfo::new(100, Some(1), "pwsh.exe", ["pwsh.exe"])
}

fn scan<'a>(agents: &'a [DetectedAgent], recent_output: bool) -> ReconcileInput<'a> {
    ReconcileInput {
        shell: ShellStatus::Running,
        scan: Some(ProcessObservation {
            agents,
            recent_output,
        }),
        signals: &[],
    }
}

fn signals(signals: &[AgentSignal]) -> ReconcileInput<'_> {
    ReconcileInput {
        shell: ShellStatus::Running,
        scan: None,
        signals,
    }
}

fn kinds(sessions: &[AgentSession]) -> Vec<(&str, u32)> {
    sessions
        .iter()
        .map(|session| (session.kind().as_str(), session.pid))
        .collect()
}

#[test]
fn two_agents_in_one_tab_keep_separate_sessions() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let both = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "claude.exe", ["claude.exe"]),
            ProcessInfo::new(102, Some(100), "opencode.exe", ["opencode.exe"]),
        ],
    );
    let outcome = reconcile(
        &registry,
        &mut sessions,
        scan(&both, true),
        &mut next_id,
        at(1),
    );
    assert!(outcome.changed);
    assert_eq!(
        kinds(&sessions),
        vec![("claude-code", 101), ("opencode", 102)]
    );
    assert!(
        sessions
            .iter()
            .all(|session| session.state == AgentState::Working)
    );
    assert_eq!(next_id, 3);

    // OpenCode reporta por OSC; Claude cambia el título. Cada señal va a su
    // sesión sin pisar la otra.
    let mut done = AgentReport::new(AgentState::Working).with_app("opencode");
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(&[
            AgentSignal::Report(done.clone()),
            AgentSignal::Title("⠂ Refactorizar".into()),
            AgentSignal::Title("✳ Claude Code".into()),
        ]),
        &mut next_id,
        at(2),
    );
    assert!(outcome.changed);
    assert_eq!(
        sessions[0].state,
        AgentState::Finished,
        "claude terminó su turno"
    );
    assert_eq!(sessions[1].state, AgentState::Working);
    assert_eq!(outcome.notifications().count(), 1);

    done.state = AgentState::Idle;
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Report(done)]),
        &mut next_id,
        at(3),
    );
    assert_eq!(sessions[1].state, AgentState::Finished);

    // Claude sale: solo su sesión se cierra; OpenCode sigue vivo.
    let only_opencode = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(102, Some(100), "opencode.exe", ["opencode.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&only_opencode, false),
        &mut next_id,
        at(4),
    );
    assert_eq!(sessions.len(), 2);
    assert!(!sessions[0].alive);
    assert!(sessions[1].alive);
    assert_eq!(sessions[1].state, AgentState::Finished);

    // Al enfocar se limpian las alertas y se retira la sesión muerta.
    assert!(acknowledge(&mut sessions, at(5)));
    assert_eq!(kinds(&sessions), vec![("opencode", 102)]);
    assert_eq!(sessions[0].state, AgentState::Idle);
}

#[test]
fn two_sessions_of_the_same_agent_are_tracked_by_pid() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "codex.exe", ["codex.exe"]),
            ProcessInfo::new(102, Some(100), "bash", ["bash"]),
            ProcessInfo::new(103, Some(102), "codex", ["codex"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(1),
    );
    assert_eq!(kinds(&sessions), vec![("codex", 101), ("codex", 103)]);
    let ids: Vec<_> = sessions.iter().map(|session| session.id).collect();

    // Un segundo escaneo idéntico no crea ni cambia nada.
    let outcome = reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(2),
    );
    assert!(!outcome.changed);
    assert_eq!(
        sessions
            .iter()
            .map(|session| session.id)
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn fallback_activity_only_drives_sessions_without_explicit_signals() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "gemini", ["gemini"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(1),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(2),
    );
    assert_eq!(sessions[0].state, AgentState::Working);
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(3),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);

    // Tras un reporte, la salida ya no decide.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Report(AgentReport::new(AgentState::Idle))]),
        &mut next_id,
        at(4),
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(5),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);
}

#[test]
fn osc_only_sessions_are_adopted_by_the_process_and_cleared() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    // Agente en WSL: solo se conoce por OSC 7501.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Report(
            AgentReport::new(AgentState::Working).with_app("opencode2"),
        )]),
        &mut next_id,
        at(1),
    );
    assert_eq!(kinds(&sessions), vec![("opencode", 0)]);

    // Un escaneo vacío no la retira (sysinfo no ve Linux).
    reconcile(
        &registry,
        &mut sessions,
        scan(&[], false),
        &mut next_id,
        at(2),
    );
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].state, AgentState::Working);

    // El proceso aparece y adopta la sesión en vez de duplicarla.
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "opencode.exe", ["opencode.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(3),
    );
    assert_eq!(kinds(&sessions), vec![("opencode", 101)]);

    // Un `clear` sobre una sesión solo-OSC inactiva la retira.
    let mut osc_only = Vec::new();
    reconcile(
        &registry,
        &mut osc_only,
        signals(&[
            AgentSignal::Report(AgentReport::new(AgentState::Idle).with_app("copilot-cli")),
            AgentSignal::Report(AgentReport::clear().with_app("copilot")),
        ]),
        &mut next_id,
        at(4),
    );
    assert!(osc_only.is_empty());
}

#[test]
fn reports_without_a_known_app_need_a_live_session() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let report = AgentSignal::Report(AgentReport::new(AgentState::Working).with_app("make"));
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(std::slice::from_ref(&report)),
        &mut next_id,
        at(1),
    );
    assert!(!outcome.changed && sessions.is_empty());
}

#[test]
fn bell_and_notifications_need_an_agent_and_latch_attention() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Bell]),
        &mut next_id,
        at(1),
    );
    assert!(!outcome.changed);

    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "agy.exe", ["agy.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(2),
    );
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Notification {
            message: Some("Permiso requerido".into()),
        }]),
        &mut next_id,
        at(3),
    );
    assert_eq!(outcome.notifications().count(), 1);
    assert_eq!(sessions[0].state, AgentState::NeedsAttention);
    assert_eq!(sessions[0].message.as_deref(), Some("Permiso requerido"));

    // La salida no borra la atención; otra campana no vuelve a avisar.
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(4),
    );
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Bell]),
        &mut next_id,
        at(5),
    );
    assert_eq!(outcome.notifications().count(), 0);
    assert_eq!(sessions[0].state, AgentState::NeedsAttention);
}

#[test]
fn shell_exit_closes_live_sessions_once() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "claude", ["claude"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(1),
    );
    let exited = ReconcileInput {
        shell: ShellStatus::Exited { success: false },
        scan: Some(ProcessObservation {
            agents: &[],
            recent_output: false,
        }),
        signals: &[],
    };
    let outcome = reconcile(&registry, &mut sessions, exited, &mut next_id, at(2));
    assert_eq!(sessions[0].state, AgentState::Error);
    assert_eq!(outcome.notifications().count(), 1);

    acknowledge(&mut sessions, at(3));
    assert!(sessions.is_empty(), "la sesión muerta se retira al enfocar");
    let outcome = reconcile(&registry, &mut sessions, exited, &mut next_id, at(4));
    assert!(!outcome.changed);
}

#[test]
fn reloaded_specs_replace_the_definition_of_live_sessions() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "gemini", ["gemini"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(1),
    );

    let custom = AgentRegistry::new(vec![CustomAgentSpec {
        id: "gemini".into(),
        label: Some("Gemini Nightly".into()),
        binaries: vec!["gemini".into()],
        ..CustomAgentSpec::default()
    }]);
    let agents = detect(
        &custom,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "gemini", ["gemini"]),
        ],
    );
    let outcome = reconcile(
        &custom,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(2),
    );
    assert!(outcome.changed);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].spec.label, "Gemini Nightly");
    assert_eq!(sessions[0].kind(), &AgentKind::new("gemini"));
}

#[test]
fn idle_title_does_not_freeze_a_detected_claude() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "claude.exe", ["claude.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(1),
    );
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("✳ Claude Code".into())]),
        &mut next_id,
        at(2),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);

    // Sin título animado, la salida sigue mandando.
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, true),
        &mut next_id,
        at(3),
    );
    assert_eq!(sessions[0].state, AgentState::Working);
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(4),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);

    // Si el título se anima, manda él: la quietud ya no lo pasa a inactivo.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("⠂ Refactorizar".into())]),
        &mut next_id,
        at(5),
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(6),
    );
    assert_eq!(sessions[0].state, AgentState::Working);
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("✳ Refactorizar".into())]),
        &mut next_id,
        at(7),
    );
    assert_eq!(sessions[0].state, AgentState::Finished);
}

#[test]
fn claude_title_creates_a_session_without_pid_and_a_foreign_title_ends_it() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    // Un spinner genérico (npm, cargo…) no crea nada.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("⠂ npm install".into())]),
        &mut next_id,
        at(1),
    );
    assert!(sessions.is_empty());

    // Claude en WSL: solo se le ve por el título.
    let outcome = reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("✳ Claude Code".into())]),
        &mut next_id,
        at(2),
    );
    assert!(outcome.changed);
    assert_eq!(kinds(&sessions), vec![("claude-code", 0)]);
    assert_eq!(sessions[0].state, AgentState::Idle);

    // Un escaneo vacío no la retira y aplica el fallback de salida.
    reconcile(
        &registry,
        &mut sessions,
        scan(&[], true),
        &mut next_id,
        at(3),
    );
    assert!(sessions[0].alive);
    assert_eq!(sessions[0].state, AgentState::Working);
    reconcile(
        &registry,
        &mut sessions,
        scan(&[], false),
        &mut next_id,
        at(4),
    );
    assert_eq!(sessions[0].state, AgentState::Idle);

    // El título animado la gobierna y no crea otra sesión.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("⠂ Refactorizar".into())]),
        &mut next_id,
        at(5),
    );
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].state, AgentState::Working);

    // Al salir, bash repone su título: la sesión se cierra.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("user@host: ~/proyecto".into())]),
        &mut next_id,
        at(6),
    );
    assert!(!sessions[0].alive);
    assert_eq!(sessions[0].state, AgentState::Finished);
}

#[test]
fn foreign_title_does_not_end_a_session_with_pid() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "claude.exe", ["claude.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(1),
    );
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("pwsh".into())]),
        &mut next_id,
        at(2),
    );
    assert!(sessions[0].alive);
}

#[test]
fn title_session_is_adopted_by_the_process() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Title("✳ Claude Code".into())]),
        &mut next_id,
        at(1),
    );
    let agents = detect(
        &registry,
        vec![
            shell(),
            ProcessInfo::new(101, Some(100), "claude.exe", ["claude.exe"]),
        ],
    );
    reconcile(
        &registry,
        &mut sessions,
        scan(&agents, false),
        &mut next_id,
        at(2),
    );
    assert_eq!(kinds(&sessions), vec![("claude-code", 101)]);
}

#[test]
fn remote_agent_over_ssh_survives_scans_that_only_see_ssh() {
    let registry = AgentRegistry::default();
    let mut sessions = Vec::new();
    let mut next_id = 1;
    // Claude Code en otra máquina: la pestaña solo tiene `ssh.exe` local.
    reconcile(
        &registry,
        &mut sessions,
        signals(&[AgentSignal::Report(
            AgentReport::new(AgentState::Working).with_app("claude"),
        )]),
        &mut next_id,
        at(1),
    );
    let local = detect(
        &registry,
        vec![ProcessInfo::new(
            100,
            Some(1),
            "ssh.exe",
            ["ssh.exe", "-t", "prod"],
        )],
    );
    assert!(local.is_empty(), "ssh no es un agente");
    for tick in 2..5 {
        reconcile(
            &registry,
            &mut sessions,
            scan(&local, true),
            &mut next_id,
            at(tick),
        );
    }
    assert_eq!(kinds(&sessions), vec![("claude-code", 0)]);
    assert_eq!(sessions[0].state, AgentState::Working);
}
