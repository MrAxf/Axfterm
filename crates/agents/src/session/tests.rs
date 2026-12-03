use std::time::Duration;

use super::*;
use crate::registry::AgentRegistry;

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn spec(id: &str) -> Arc<AgentSpec> {
    AgentRegistry::default()
        .get(&AgentKind::new(id))
        .cloned()
        .unwrap_or_else(|| panic!("agente integrado {id}"))
}

fn session(id: u64, kind: &str, pid: u32, seconds: u64) -> AgentSession {
    AgentSession::new(id, spec(kind), pid, at(seconds))
}

#[test]
fn reports_keep_only_resumable_session_ids() {
    let mut opencode = session(1, "opencode", 10, 1);
    let mut report = AgentReport::new(AgentState::Working);
    report.id = Some("opencode".into());
    opencode.apply_report(&report, at(2));
    assert_eq!(opencode.external_id, None, "el registro raíz no es sesión");

    report.id = Some("ses_dedee5759ffe9Dkg5yMdr6d3xb".into());
    opencode.apply_report(&report, at(3));
    assert_eq!(
        opencode.external_id.as_deref(),
        Some("ses_dedee5759ffe9Dkg5yMdr6d3xb")
    );

    // Un reporte posterior sin id (raíz) no borra la sesión conocida.
    opencode.apply_report(&AgentReport::new(AgentState::Idle), at(4));
    assert_eq!(
        opencode.external_id.as_deref(),
        Some("ses_dedee5759ffe9Dkg5yMdr6d3xb")
    );

    let mut copilot = session(2, "copilot", 11, 1);
    let mut report = AgentReport::new(AgentState::Working);
    report.id = Some("0cb916db-26aa-40f2-86b5-1ba81b225fd2".into());
    copilot.apply_report(&report, at(2));
    assert_eq!(
        copilot.external_id.as_deref(),
        Some("0cb916db-26aa-40f2-86b5-1ba81b225fd2")
    );

    // Un agente sin formato de id nunca guarda ids.
    let mut agy = session(3, "agy", 12, 1);
    agy.apply_report(&report, at(2));
    assert_eq!(agy.external_id, None);
}

#[test]
fn terminal_title_selects_the_session_shown_by_opencode() {
    let first = "ses_dedee5759ffe9Dkg5yMdr6d3xb";
    let second = "ses_dee4ccdc5ffeJkW0PVp9sp4yNj";
    let mut shared = session(1, "opencode", 10, 1);
    let mut report = AgentReport::new(AgentState::Working);
    report.id = Some(first.into());
    report.title = Some("Alpha".into());
    shared.apply_report(&report, at(2));
    report.id = Some(second.into());
    report.title = Some("Beta".into());
    shared.apply_report(&report, at(3));

    assert_eq!(shared.resume_session_id(Some("OC | Alpha")), Some(first));
    assert_eq!(shared.resume_session_id(Some("OC | Beta")), Some(second));
    // Sin coincidencia queda el último id válido como fallback.
    assert_eq!(shared.resume_session_id(None), Some(second));
    assert_eq!(
        shared.resume_command(Some("opencode2"), Some("OC | Alpha")),
        Some(format!("opencode2 --session {first}"))
    );

    let mut only = session(2, "opencode", 11, 1);
    let mut report = AgentReport::new(AgentState::Working);
    report.id = Some(first.into());
    report.title = Some("Alpha".into());
    only.apply_report(&report, at(2));
    assert_eq!(only.resume_session_id(Some("shell")), Some(first));
}

#[test]
fn a_report_replaces_the_whole_record() {
    let mut session = session(1, "copilot", 10, 1);
    let mut report = AgentReport::new(AgentState::Working);
    report.app = Some("opencode".into());
    report.message = Some("Compilando".into());
    report.progress = Some(40);
    let transition = session.apply_report(&report, at(2));
    assert!(!transition.notify);
    assert_eq!(transition.to, AgentState::Working);
    assert_eq!(session.progress, Some(40));
    assert_eq!(session.message.as_deref(), Some("Compilando"));

    let transition = session.apply_report(&AgentReport::new(AgentState::Finished), at(3));
    assert!(transition.notify);
    assert_eq!(transition.from, AgentState::Working);
    assert_eq!(transition.to, AgentState::Finished);

    session.apply_report(&AgentReport::new(AgentState::Idle), at(3));
    assert_eq!(session.app, None);
    assert_eq!(session.message, None);
    assert_eq!(session.progress, None);
}

#[test]
fn opencode_idle_after_working_finishes_once() {
    let mut session = session(1, "opencode", 10, 1);
    session.apply_report(&AgentReport::new(AgentState::Working), at(2));

    let transition = session.apply_report(&AgentReport::new(AgentState::Idle), at(3));
    assert_eq!(transition.from, AgentState::Working);
    assert_eq!(transition.to, AgentState::Finished);
    assert!(transition.notify);

    // OpenCode repite `idle` en el registro raíz y `clear` en el de la
    // sesión; ninguno debe borrar el resultado pendiente.
    let transition = session.apply_report(&AgentReport::new(AgentState::Idle), at(4));
    assert!(!transition.notify);
    assert_eq!(session.state, AgentState::Finished);
    let transition = session.apply_report(&AgentReport::clear(), at(5));
    assert!(!transition.notify);
    assert_eq!(session.state, AgentState::Finished);

    // Un turno nuevo vuelve a trabajar con normalidad.
    session.apply_report(&AgentReport::new(AgentState::Working), at(6));
    assert_eq!(session.state, AgentState::Working);
}

#[test]
fn opencode_clear_after_working_finishes() {
    let mut session = session(1, "opencode", 10, 1);
    session.apply_report(&AgentReport::new(AgentState::Working), at(2));
    let transition = session.apply_report(&AgentReport::clear(), at(3));
    assert_eq!(transition.to, AgentState::Finished);
    assert!(transition.notify);
}

#[test]
fn opencode_idle_without_a_working_report_does_not_finish() {
    let mut session = session(1, "opencode", 10, 1);
    // La salida inicial de la TUI basta para marcar Working en el escaneo,
    // pero no es un turno de trabajo reportado por OSC.
    session.apply_output_activity(at(2));
    assert_eq!(session.state, AgentState::Working);

    let transition = session.apply_report(&AgentReport::new(AgentState::Idle), at(3));
    assert_eq!(transition.to, AgentState::Idle);
    assert!(!transition.notify);
    assert!(session.reported);
}

#[test]
fn agents_without_the_quirk_stay_idle_after_working() {
    for kind in ["copilot", "claude-code", "codex"] {
        let mut session = session(1, kind, 11, 1);
        session.apply_report(&AgentReport::new(AgentState::Working), at(2));
        let transition = session.apply_report(&AgentReport::new(AgentState::Idle), at(3));
        assert_eq!(transition.to, AgentState::Idle, "{kind}");
        assert!(!transition.notify);
    }
}

#[test]
fn blocked_reports_keep_kind_and_progress() {
    let mut session = session(1, "copilot", 11, 1);
    let mut report = AgentReport::new(AgentState::NeedsAttention);
    report.attention = Some(AttentionKind::Question);
    report.progress = Some(10);
    report.message = Some("¿Sobrescribir?".into());
    session.apply_report(&report, at(2));
    assert_eq!(session.attention, Some(AttentionKind::Question));
    assert_eq!(session.progress, Some(10));
    assert!(session.needs_attention());
}

#[test]
fn claude_title_hints_drive_the_state_and_finish_turns() {
    let mut session = session(1, "claude-code", 20, 1);
    assert!(!session.apply_title("✳ Claude Code", at(2)).notify);
    assert_eq!(session.state, AgentState::Idle);
    // Un título en reposo no quita el mando a la actividad de salida.
    assert!(!session.title_animates && !session.has_explicit_signal());

    session.apply_title("⠂ Refactorizar", at(3));
    assert_eq!(session.state, AgentState::Working);
    assert!(session.title_animates && session.has_explicit_signal());

    let transition = session.apply_title("✳ Refactorizar", at(4));
    assert_eq!(transition.to, AgentState::Finished);
    assert!(transition.notify);
    // Otro `✳` no borra el resultado pendiente.
    assert!(!session.apply_title("✳ Refactorizar", at(5)).notify);
    assert_eq!(session.state, AgentState::Finished);

    // Un título sin pista no cambia nada.
    session.apply_title("pwsh", at(6));
    assert_eq!(session.state, AgentState::Finished);
}

#[test]
fn idle_title_after_output_activity_does_not_finish_a_turn() {
    let mut session = session(1, "claude-code", 20, 1);
    session.apply_title("✳ Claude Code", at(2));
    // El arranque de la TUI produce salida: no es un turno terminado.
    session.apply_output_activity(at(3));
    assert_eq!(session.state, AgentState::Working);
    let transition = session.apply_title("✳ Claude Code", at(4));
    assert_eq!(transition.to, AgentState::Idle);
    assert!(!transition.notify);
}

#[test]
fn title_signals_are_ignored_once_the_agent_reports() {
    let mut session = session(1, "claude-code", 20, 1);
    session.apply_report(&AgentReport::new(AgentState::Working), at(2));
    session.apply_title("✳ Claude Code", at(3));
    assert_eq!(session.state, AgentState::Working);
}

#[test]
fn title_attention_latches_like_a_bell() {
    let mut session = session(1, "codex", 20, 1);
    let transition = session.apply_title_signal(TitleSignal::NeedsAttention, at(2));
    assert!(transition.notify);
    assert!(
        !session
            .apply_title_signal(TitleSignal::NeedsAttention, at(3))
            .notify
    );
    session.apply_title_signal(TitleSignal::Idle, at(4));
    assert_eq!(session.state, AgentState::NeedsAttention);
    session.apply_title_signal(TitleSignal::Working, at(5));
    assert_eq!(session.state, AgentState::Working);
}

#[test]
fn done_and_error_survive_the_process_but_working_does_not() {
    let mut done = session(1, "opencode", 10, 1);
    done.apply_report(&AgentReport::new(AgentState::Finished), at(2));
    let transition = done.process_gone(Some(true), at(3));
    assert_eq!(done.state, AgentState::Finished);
    assert!(!transition.notify);
    assert!(!done.alive);

    let mut working = session(2, "opencode", 10, 1);
    working.apply_report(&AgentReport::new(AgentState::Working), at(2));
    working.process_gone(None, at(3));
    assert_eq!(working.state, AgentState::Finished);

    let mut idle = session(3, "opencode", 10, 1);
    idle.process_gone(None, at(3));
    assert_eq!(idle.state, AgentState::Stopped);
}

#[test]
fn shell_exit_uses_the_exit_code_as_fallback() {
    let mut session = session(1, "opencode", 10, 1);
    session.apply_report(&AgentReport::new(AgentState::Working), at(2));
    let transition = session.shell_exited(false, at(3));
    assert_eq!(session.state, AgentState::Error);
    assert!(transition.notify);

    let mut success = AgentSession::new(2, spec("opencode"), 12, at(1));
    success.shell_exited(true, at(4));
    assert_eq!(success.state, AgentState::Finished);
}

#[test]
fn attention_latches_until_acknowledged() {
    let mut session = session(1, "opencode", 10, 1);
    session.apply_attention(None, Some("campana".into()), at(2));
    assert_eq!(session.state, AgentState::NeedsAttention);
    session.apply_output_activity(at(3));
    assert_eq!(session.state, AgentState::NeedsAttention);
    assert!(!session.is_stale_on_focus());
    assert!(session.acknowledge(at(4)));
    assert_eq!(session.state, AgentState::Idle);
    assert_eq!(session.message, None);
    assert!(!session.acknowledge(at(5)));
}

#[test]
fn focus_removes_sessions_whose_process_is_gone() {
    let mut gone = session(2, "opencode", 11, 1);
    gone.process_gone(None, at(2));
    assert!(!gone.state.is_terminal_alert() && gone.is_stale_on_focus());

    let mut settled = session(3, "opencode", 12, 1);
    settled.apply_report(&AgentReport::new(AgentState::Finished), at(2));
    settled.process_gone(Some(true), at(3));
    // Terminado sin proceso se retira al enfocar, no antes.
    assert!(!settled.is_stale_on_focus());
    settled.acknowledge(at(4));
    assert!(settled.is_stale_on_focus());
}

#[test]
fn duration_counts_from_the_start() {
    let session = session(1, "gemini", 10, 5);
    assert_eq!(session.duration(at(65)), Duration::from_secs(60));
    assert_eq!(session.duration(at(1)), Duration::ZERO);
    assert_eq!(session.kind(), &AgentKind::new("gemini"));
}
