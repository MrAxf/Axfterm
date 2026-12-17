//! Traduce cada orden a peticiones. Las esperas sondean desde aquí, sin
//! retener nada en la ventana.

use std::io::Read as _;
use std::time::{Duration, Instant};

use axf_control::{
    Answer, Call, CallError, ControlClient, ErrorCode, Failure, NewAgent, NewTerminal,
    TerminalInfo, TerminalState,
};

use crate::args::{AgentCommand, Command, Place, ProjectCommand, TerminalCommand};
use crate::wait::{AgentWait, Step, terminal_idle};

/// Cada cuánto se sondea.
const POLL: Duration = Duration::from_millis(250);
/// Líneas en las que se busca con `terminal wait --match`.
const MATCH_LINES: usize = 500;

pub(crate) fn run(command: Command) -> Result<Answer, CallError> {
    let client = ControlClient::from_env()?;
    match command {
        Command::Status => client.call(Call::Status),
        Command::Project(ProjectCommand::List) => client.call(Call::ProjectList),
        Command::Terminal(command) => terminal(&client, command),
        Command::Agent(command) => agent(&client, command),
    }
}

fn terminal(client: &ControlClient, command: TerminalCommand) -> Result<Answer, CallError> {
    match command {
        TerminalCommand::List { project } => client.call(Call::TerminalList {
            project: project.map(project_ref),
        }),
        TerminalCommand::Get { id } => client.call(Call::TerminalGet { id }),
        TerminalCommand::Open { id } => client.call(Call::TerminalOpen { id }),
        TerminalCommand::New {
            place,
            profile,
            run,
        } => {
            let place = resolve(place);
            client.call(Call::TerminalNew(NewTerminal {
                project: place.project,
                profile,
                cwd: place.cwd,
                title: place.title,
                run,
                focus: place.focus,
            }))
        }
        TerminalCommand::Run { id, command } => client.call(Call::TerminalRun { id, command }),
        TerminalCommand::Send { id, text, keys } => client.call(Call::TerminalSend {
            id,
            text,
            keys: keys.into_iter().map(Into::into).collect(),
        }),
        TerminalCommand::Read { id, lines } => client.call(Call::TerminalRead { id, lines }),
        TerminalCommand::Wait {
            id,
            pattern: Some(pattern),
            timeout,
            ..
        } => wait_match(client, &id, &pattern, Duration::from_secs(timeout)),
        TerminalCommand::Wait { id, timeout, .. } => {
            wait_idle(client, &id, Duration::from_secs(timeout))
        }
        TerminalCommand::Close { id, force } => client.call(Call::TerminalClose { id, force }),
    }
}

fn agent(client: &ControlClient, command: AgentCommand) -> Result<Answer, CallError> {
    match command {
        AgentCommand::Kinds => client.call(Call::AgentKinds),
        AgentCommand::List { project } => {
            let answer = client.call(Call::TerminalList {
                project: project.map(project_ref),
            })?;
            Ok(match answer {
                Answer::Terminals(mut terminals) => {
                    terminals.retain(|terminal| terminal.agent.is_some());
                    Answer::Terminals(terminals)
                }
                other => other,
            })
        }
        AgentCommand::Get { id } => {
            let info = get(client, &id)?;
            if info.agent.is_none() {
                return Err(no_agent(&id));
            }
            Ok(Answer::Terminal(Box::new(info)))
        }
        AgentCommand::Start {
            kind,
            place,
            prompt,
            prompt_file,
            wait,
            timeout,
        } => {
            let prompt = match prompt_file {
                Some(file) => Some(read_prompt(&file)?),
                None => prompt,
            };
            let waiting = wait.then(|| AgentWait::new(Vec::new(), prompt.is_some()));
            let place = resolve(place);
            let answer = client.call(Call::AgentStart(NewAgent {
                kind,
                project: place.project,
                cwd: place.cwd,
                title: place.title,
                prompt,
                focus: place.focus,
            }))?;
            match (&answer, waiting) {
                (Answer::Terminal(info), Some(waiting)) => {
                    wait_agent(client, &info.id, waiting, Duration::from_secs(timeout))
                }
                _ => Ok(answer),
            }
        }
        AgentCommand::Prompt {
            id,
            text,
            file,
            wait,
            timeout,
        } => {
            let text = match file {
                Some(file) => read_prompt(&file)?,
                None => text.unwrap_or_default(),
            };
            let call = Call::AgentPrompt {
                id: id.clone(),
                text,
            };
            let answer = client.call(call)?;
            if !wait {
                return Ok(answer);
            }
            let waiting = AgentWait::new(Vec::new(), true);
            wait_agent(client, &id, waiting, Duration::from_secs(timeout))
        }
        AgentCommand::Wait { id, until, timeout } => {
            let until = until.into_iter().map(Into::into).collect();
            let waiting = AgentWait::new(until, false);
            wait_agent(client, &id, waiting, Duration::from_secs(timeout))
        }
    }
}

fn wait_agent(
    client: &ControlClient,
    id: &str,
    mut wait: AgentWait,
    timeout: Duration,
) -> Result<Answer, CallError> {
    let started = Instant::now();
    loop {
        let info = get(client, id)?;
        if matches!(info.state, TerminalState::Exited | TerminalState::Failed) {
            return Err(refuse(id, ErrorCode::NotRunning, "La terminal terminó."));
        }
        let status = info.agent.as_ref().map(|agent| agent.state);
        match wait.step(status, started.elapsed()) {
            Step::Done => return Ok(Answer::Terminal(Box::new(info))),
            Step::NoAgent => return Err(no_agent(id)),
            Step::Stalled => {
                return Err(refuse(
                    id,
                    ErrorCode::AgentStalled,
                    "El prompt se envió, pero el agente no empezó a trabajar. Mira su pantalla con `axf terminal read`.",
                ));
            }
            Step::Wait => pause(id, started, timeout)?,
        }
    }
}

fn wait_idle(client: &ControlClient, id: &str, timeout: Duration) -> Result<Answer, CallError> {
    let started = Instant::now();
    let mut first_scan = None;
    loop {
        let info = get(client, id)?;
        let first = *first_scan.get_or_insert(info.scan);
        if terminal_idle(&info, first) {
            return Ok(Answer::Terminal(Box::new(info)));
        }
        pause(id, started, timeout)?;
    }
}

fn wait_match(
    client: &ControlClient,
    id: &str,
    pattern: &str,
    timeout: Duration,
) -> Result<Answer, CallError> {
    let started = Instant::now();
    loop {
        // El estado antes que el texto: así se ve lo último que escribió.
        let state = get(client, id)?.state;
        if !matches!(state, TerminalState::NotStarted | TerminalState::Starting) {
            let answer = client.call(Call::TerminalRead {
                id: Some(id.to_owned()),
                lines: Some(MATCH_LINES),
            })?;
            if let Answer::Text(text) = answer
                && let Some(line) = text.lines().rfind(|line| line.contains(pattern))
            {
                return Ok(Answer::Text(line.to_owned()));
            }
            if state != TerminalState::Running {
                return Err(refuse(
                    id,
                    ErrorCode::NotRunning,
                    "La terminal terminó sin mostrar el texto.",
                ));
            }
        }
        pause(id, started, timeout)?;
    }
}

/// Duerme hasta la siguiente lectura o falla si se agotó el tiempo.
fn pause(id: &str, started: Instant, timeout: Duration) -> Result<(), CallError> {
    let left = timeout.saturating_sub(started.elapsed());
    if left.is_zero() {
        return Err(refuse(
            id,
            ErrorCode::Timeout,
            "Se agotó el tiempo de espera.",
        ));
    }
    std::thread::sleep(POLL.min(left));
    Ok(())
}

fn get(client: &ControlClient, id: &str) -> Result<TerminalInfo, CallError> {
    let id = Some(id.to_owned());
    match client.call(Call::TerminalGet { id })? {
        Answer::Terminal(info) => Ok(*info),
        _ => Err(CallError::Channel("respuesta inesperada".into())),
    }
}

fn no_agent(id: &str) -> CallError {
    refuse(id, ErrorCode::NoAgent, "No hay un agente en la terminal.")
}

fn refuse(id: &str, code: ErrorCode, message: &str) -> CallError {
    CallError::Refused(Failure {
        terminal: Some(id.to_owned()),
        ..Failure::new(code, message)
    })
}

fn read_prompt(file: &str) -> Result<String, CallError> {
    let read = if file == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(file)
    };
    read.map_err(|error| {
        CallError::Refused(Failure::new(
            ErrorCode::InvalidRequest,
            format!("No se pudo leer el prompt de «{file}»: {error}"),
        ))
    })
}

fn resolve(place: Place) -> Place {
    Place {
        project: place.project.map(project_ref),
        cwd: place.cwd.map(|cwd| absolute(&cwd)),
        ..place
    }
}

/// Un proyecto con pinta de ruta relativa (`.`, `..\api`) se resuelve aquí:
/// la ventana no conoce el directorio de quien llama.
fn project_ref(project: String) -> String {
    if project.starts_with('.') {
        absolute(&project)
    } else {
        project
    }
}

/// Ruta absoluta; las POSIX (`/…`) son de WSL y se dejan como están.
fn absolute(path: &str) -> String {
    if path.starts_with('/') {
        return path.to_owned();
    }
    std::path::absolute(path).map_or_else(
        |_| path.to_owned(),
        |path| path.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_relative_paths_are_resolved() {
        assert_eq!(project_ref("web".into()), "web");
        assert_eq!(project_ref("p3".into()), "p3");
        assert_eq!(absolute("/home/me"), "/home/me");
        let here = std::env::current_dir().expect("directorio");
        assert_eq!(project_ref(".".into()), here.to_string_lossy());
    }
}
