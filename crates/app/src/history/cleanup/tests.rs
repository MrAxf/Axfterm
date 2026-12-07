use axf_agents::{AgentKind, AgentRegistry};
use axf_core::EngineBench;

use super::*;

fn snapshot(cols: usize, rows: usize, bytes: &[u8]) -> TerminalSnapshot {
    let mut engine = EngineBench::new(cols, rows, 8, 16);
    engine.advance(bytes);
    engine.snapshot()
}

fn spec(id: &str) -> AgentSpec {
    let registry = AgentRegistry::default();
    registry
        .get(&AgentKind::new(id))
        .map(|spec| (**spec).clone())
        .unwrap_or_else(|| panic!("falta {id}"))
}

fn screen(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

#[test]
fn prompts_of_common_shells_are_split() {
    assert_eq!(split_prompt(r"PS C:\app> cargo test"), Some("cargo test"));
    assert_eq!(split_prompt(r"PS C:\app> echo a > b"), Some("echo a > b"));
    assert_eq!(split_prompt("ana@pc:~/app$ ls -la"), Some("ls -la"));
    assert_eq!(split_prompt("❯ git status"), Some("git status"));
    assert_eq!(split_prompt(r"PS C:\app>"), Some(""));
    assert_eq!(split_prompt("Compilando 3 crates"), None);
}

#[test]
fn shell_input_is_rescued_and_the_prompt_row_removed() {
    let mut snap = snapshot(
        40,
        6,
        b"PS C:\\app> dir\r\nfichero.txt\r\nPS C:\\app> cargo te\x1b[2mst --all\x1b[0m\x1b[8D",
    );
    let cleaned = clean(snap.clone(), None);
    assert_eq!(cleaned.pending_input.as_deref(), Some("cargo te"));
    assert_eq!(
        cleaned.snapshot.lines_text(),
        vec![r"PS C:\app> dir", "fichero.txt"]
    );

    // Prompt vacío: se quita igual para no duplicarlo, sin texto pendiente.
    snap = snapshot(40, 6, b"hola\r\nPS C:\\app> ");
    let cleaned = clean(snap, None);
    assert_eq!(cleaned.pending_input, None);
    assert_eq!(cleaned.snapshot.lines_text(), vec!["hola"]);
}

#[test]
fn a_running_program_line_is_left_alone() {
    let snap = snapshot(40, 6, b"$ cargo build\r\n   Compiling axf_core");
    let cleaned = clean(snap, None);
    assert_eq!(cleaned.pending_input, None);
    assert_eq!(
        cleaned.snapshot.lines_text(),
        vec!["$ cargo build", "   Compiling axf_core"]
    );
}

#[test]
fn claude_box_input_with_continuation_rows() {
    let markers = spec("claude-code").input_markers;
    let rows = screen(&[
        "> pregunta anterior",
        "● respuesta",
        "╭──────────────────────────╮",
        "│ > arregla el test de     │",
        "│   snapshot por favor     │",
        "╰──────────────────────────╯",
        "  ? for shortcuts",
    ]);
    assert_eq!(
        agent_input(&rows, &markers).as_deref(),
        Some("arregla el test de\nsnapshot por favor")
    );
}

#[test]
fn claude_rule_style_input_and_empty_box() {
    let markers = spec("claude-code").input_markers;
    let rows = screen(&["────────────", "> hola", "────────────"]);
    assert_eq!(agent_input(&rows, &markers).as_deref(), Some("hola"));
    // Caja vacía (el placeholder atenuado ya no llega): nada pendiente,
    // aunque más arriba haya prompts antiguos.
    let rows = screen(&["> pregunta anterior", "╭────╮", "│ >  │", "╰────╯"]);
    assert_eq!(agent_input(&rows, &markers), None);
}

#[test]
fn codex_input_marker() {
    let markers = spec("codex").input_markers;
    let rows = screen(&["› explica este repo", "", "  ⏎ send"]);
    assert_eq!(
        agent_input(&rows, &markers).as_deref(),
        Some("explica este repo")
    );
}

#[test]
fn agent_history_is_cut_at_its_invocation() {
    let claude = spec("claude-code");
    let snap = snapshot(
        40,
        6,
        b"PS C:\\app> git status\r\nlimpio\r\nPS C:\\app> claude\r\n\xe2\x95\xad\xe2\x94\x80\xe2\x95\xae\r\n> hola\r\n\xe2\x97\x8f respuesta",
    );
    let agent = AgentContext {
        spec: &claude,
        commands: Vec::new(),
    };
    let cleaned = clean(snap, Some(&agent));
    assert_eq!(
        cleaned.snapshot.lines_text(),
        vec![r"PS C:\app> git status", "limpio"]
    );
}

#[test]
fn profile_override_and_full_paths_are_recognised() {
    let opencode = spec("opencode");
    let agent = AgentContext {
        spec: &opencode,
        commands: vec!["oc2 --model x".into()],
    };
    let snap = snapshot(40, 6, b"$ echo uno\r\nuno\r\n$ oc2 --model x\r\nTUI");
    let cleaned = clean(snap, Some(&agent));
    assert_eq!(cleaned.snapshot.lines_text(), vec!["$ echo uno", "uno"]);

    let claude = spec("claude-code");
    let agent = AgentContext {
        spec: &claude,
        commands: Vec::new(),
    };
    let snap = snapshot(
        60,
        6,
        b"PS C:\\> & \"C:\\bin\\claude.exe\" --resume x\r\nTUI",
    );
    assert!(clean(snap, Some(&agent)).snapshot.is_empty());
}

#[test]
fn without_invocation_the_whole_history_is_dropped() {
    let claude = spec("claude-code");
    let agent = AgentContext {
        spec: &claude,
        commands: Vec::new(),
    };
    let mut bytes = Vec::new();
    for line in 0..10 {
        bytes.extend_from_slice(format!("linea {line}\r\n").as_bytes());
    }
    bytes.extend_from_slice(b"ultima");
    let cleaned = clean(snapshot(30, 4, &bytes), Some(&agent));
    assert!(cleaned.snapshot.is_empty());
}

#[test]
fn classic_tui_that_cleared_the_scrollback_leaves_nothing() {
    let claude = spec("claude-code");
    let agent = AgentContext {
        spec: &claude,
        commands: Vec::new(),
    };
    // El modo clásico redibuja borrando pantalla e historial y reimprime la
    // conversación: la línea `claude` desaparece.
    let mut bytes = "PS C:\\app> claude\r\n> primera\r\n● uno\r\n"
        .as_bytes()
        .to_vec();
    bytes.extend_from_slice(b"\x1b[2J\x1b[3J\x1b[H");
    for turn in 0..8 {
        bytes.extend_from_slice(format!("> pregunta {turn}\r\n● respuesta\r\n").as_bytes());
    }
    bytes.extend_from_slice(b"> ");
    let cleaned = clean(snapshot(30, 5, &bytes), Some(&agent));
    assert!(
        cleaned.snapshot.is_empty(),
        "{:?}",
        cleaned.snapshot.lines_text()
    );
}
