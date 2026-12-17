//! Salida: texto para personas, JSON para programas y códigos de salida.

use std::io::Write as _;
use std::process::ExitCode;

use axf_control::{Answer, CallError, ErrorCode, TerminalInfo, TerminalState};
use serde_json::{Value, json};

/// Fuera de una terminal de Axfterm.
const OUTSIDE: u8 = 3;
/// Tiempo agotado.
const TIMEOUT: u8 = 4;

const TERMINAL_HEADER: [&str; 6] = ["ID", "PROYECTO", "ESTADO", "AGENTE", "TÍTULO", "DIRECTORIO"];

pub(crate) fn success(answer: &Answer, as_json: bool) -> ExitCode {
    let text = if as_json {
        to_json(answer).to_string()
    } else {
        to_text(answer)
    };
    if !text.is_empty() {
        // Un lector que cerró su tubería (`| head`) no es un error.
        let _ = writeln!(std::io::stdout().lock(), "{text}");
    }
    ExitCode::SUCCESS
}

pub(crate) fn failure(error: &CallError, as_json: bool) -> ExitCode {
    let text = if as_json {
        error_json(error).to_string()
    } else {
        error_text(error)
    };
    let _ = writeln!(std::io::stderr().lock(), "{text}");
    ExitCode::from(exit_code(error))
}

fn exit_code(error: &CallError) -> u8 {
    match error {
        CallError::Outside => OUTSIDE,
        CallError::Refused(failure) if failure.code == ErrorCode::Timeout => TIMEOUT,
        CallError::Refused(_) | CallError::Channel(_) => 1,
    }
}

fn error_text(error: &CallError) -> String {
    let mut text = format!("axf: {error}");
    if let CallError::Refused(failure) = error {
        if let Some(terminal) = &failure.terminal {
            text.push_str(&format!("\nTerminal: {terminal}"));
        }
        if let Some(screen) = &failure.screen {
            text.push_str(&format!("\nPantalla:\n{screen}"));
        }
    }
    text
}

fn error_json(error: &CallError) -> Value {
    let error = match error {
        CallError::Refused(failure) => json!(failure),
        CallError::Outside => json!({ "code": "outside", "message": error.to_string() }),
        CallError::Channel(_) => json!({ "code": "unavailable", "message": error.to_string() }),
    };
    json!({ "error": error })
}

fn to_json(answer: &Answer) -> Value {
    match answer {
        Answer::Done => json!({ "ok": true }),
        Answer::Status(status) => json!(status),
        Answer::Projects(projects) => json!({ "projects": projects }),
        Answer::Terminals(terminals) => json!({ "terminals": terminals }),
        Answer::Terminal(terminal) => json!({ "terminal": terminal }),
        Answer::Text(text) => json!({ "text": text }),
        Answer::Kinds(kinds) => json!({ "agents": kinds }),
    }
}

fn to_text(answer: &Answer) -> String {
    match answer {
        Answer::Done => String::new(),
        Answer::Text(text) => text.clone(),
        Answer::Status(status) => format!(
            "Axfterm {}\nTerminal: {}\nProyecto: {} ({})",
            status.version, status.terminal, status.project_name, status.project
        ),
        Answer::Projects(projects) => table(
            &["ID", "NOMBRE", "HOST", "TERMINALES", "AGENTES", "RUTA"],
            projects
                .iter()
                .map(|project| {
                    let mark = if project.current { "*" } else { "" };
                    vec![
                        format!("{}{mark}", project.id),
                        project.name.clone(),
                        project.host.clone(),
                        project.terminals.to_string(),
                        project.agents.to_string(),
                        project.root.clone(),
                    ]
                })
                .collect(),
        ),
        Answer::Terminals(terminals) => {
            table(&TERMINAL_HEADER, terminals.iter().map(row).collect())
        }
        Answer::Terminal(terminal) => table(&TERMINAL_HEADER, vec![row(terminal)]),
        Answer::Kinds(kinds) => table(
            &["ID", "NOMBRE", "COMANDO"],
            kinds
                .iter()
                .map(|kind| vec![kind.id.clone(), kind.label.clone(), kind.command.clone()])
                .collect(),
        ),
    }
}

/// Fila de una terminal: `*` es la enfocada y `@` la propia.
fn row(terminal: &TerminalInfo) -> Vec<String> {
    let focused = if terminal.focused { "*" } else { "" };
    let own = if terminal.own { "@" } else { "" };
    vec![
        format!("{}{focused}{own}", terminal.id),
        terminal.project_name.clone(),
        state(terminal),
        terminal.agent.as_ref().map_or_else(
            || "-".to_owned(),
            |agent| format!("{}: {}", agent.kind, key(&agent.state)),
        ),
        terminal.title.clone(),
        terminal.cwd.clone().unwrap_or_else(|| "-".to_owned()),
    ]
}

fn state(terminal: &TerminalInfo) -> String {
    match (terminal.state, terminal.exit_code, terminal.busy) {
        (TerminalState::Exited, Some(code), _) => format!("exited ({code})"),
        (TerminalState::Running, _, Some(true)) => "busy".to_owned(),
        (state, _, _) => key(&state),
    }
}

/// Nombre de un estado tal como va en el JSON.
fn key(value: &impl serde::Serialize) -> String {
    json!(value).as_str().unwrap_or_default().to_owned()
}

fn table(header: &[&str], rows: Vec<Vec<String>>) -> String {
    let mut lines: Vec<Vec<String>> = vec![header.iter().map(|cell| (*cell).to_owned()).collect()];
    lines.extend(rows);
    let width = |column: usize| {
        lines
            .iter()
            .filter_map(|line| line.get(column))
            .map(|cell| cell.chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..header.len()).map(width).collect();
    let aligned: Vec<String> = lines
        .iter()
        .map(|line| {
            let cells: Vec<String> = line
                .iter()
                .zip(&widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect();
            cells.join("  ").trim_end().to_owned()
        })
        .collect();
    aligned.join("\n")
}

#[cfg(test)]
mod tests {
    use axf_control::Failure;

    use super::*;

    #[test]
    fn exit_codes_tell_outside_and_timeout_apart() {
        let refused = |code| CallError::Refused(Failure::new(code, "x"));
        assert_eq!(exit_code(&CallError::Outside), 3);
        assert_eq!(exit_code(&refused(ErrorCode::Timeout)), 4);
        assert_eq!(exit_code(&refused(ErrorCode::Busy)), 1);
    }

    #[test]
    fn errors_carry_their_code() {
        let error = CallError::Refused(Failure::new(ErrorCode::PromptNotAccepted, "x"));
        assert_eq!(error_json(&error)["error"]["code"], "prompt_not_accepted");
        assert_eq!(error_json(&CallError::Outside)["error"]["code"], "outside");
    }

    #[test]
    fn tables_align_by_characters() {
        let text = table(&["ID", "Ñ"], vec![vec!["t100".into(), "á".into()]]);
        assert_eq!(text, "ID    Ñ\nt100  á");
    }
}
