//! Máquina de estados que delimita OSC (`ESC ]` ... `BEL` o `ESC \`) y las
//! despacha según su código.

use super::OSC_LIMIT;
use super::notify::{file_uri_to_path, notification_text};
use super::program_status::{PROGRAM_STATUS_REPLY, is_program_status_query, parse_program_status};
use crate::engine::TerminalEvent;

/// Resultado de escanear un bloque de bytes.
#[derive(Default)]
pub(crate) struct ScanOutput {
    /// Eventos para la UI.
    pub(crate) events: Vec<TerminalEvent>,
    /// Respuestas que hay que escribir al PTY.
    pub(crate) replies: Vec<Vec<u8>>,
}

/// Escáner incremental: conserva el estado entre bloques del PTY.
#[derive(Default)]
pub(crate) struct OscScanner {
    state: OscState,
    body: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum OscState {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

impl OscScanner {
    /// Procesa un bloque de bytes del PTY.
    pub(crate) fn advance(&mut self, bytes: &[u8]) -> ScanOutput {
        let mut output = ScanOutput::default();
        for &byte in bytes {
            match self.state {
                OscState::Ground => {
                    if byte == 0x1b {
                        self.state = OscState::Esc;
                    }
                }
                OscState::Esc => {
                    if byte == b']' {
                        self.body.clear();
                        self.state = OscState::Osc;
                    } else if byte != 0x1b {
                        self.state = OscState::Ground;
                    }
                }
                OscState::Osc => match byte {
                    0x07 => {
                        if let Some(event) = self.finish(&mut output) {
                            output.events.push(event);
                        }
                        self.state = OscState::Ground;
                    }
                    0x1b => self.state = OscState::OscEsc,
                    _ => {
                        if self.body.len() < OSC_LIMIT {
                            self.body.push(byte);
                        }
                    }
                },
                OscState::OscEsc => {
                    if byte == b'\\' {
                        if let Some(event) = self.finish(&mut output) {
                            output.events.push(event);
                        }
                        self.state = OscState::Ground;
                    } else {
                        // Un ESC que no forma ST aborta el OSC; si empieza otra
                        // secuencia, la procesamos desde Ground. Así una OSC
                        // truncada no se traga la siguiente OSC válida.
                        self.body.clear();
                        self.state = if byte == 0x1b {
                            OscState::Esc
                        } else {
                            OscState::Ground
                        };
                    }
                }
            }
        }
        output
    }

    fn finish(&mut self, output: &mut ScanOutput) -> Option<TerminalEvent> {
        let body = std::mem::take(&mut self.body);
        let (code, payload) = split_osc(&body)?;
        match code {
            7 => file_uri_to_path(payload).map(TerminalEvent::Cwd),
            9 | 777 | 1337 => notification_text(code, payload)
                .map(|text| TerminalEvent::Attention((!text.is_empty()).then_some(text))),
            22 => Some(TerminalEvent::MouseCursor(payload.to_owned())),
            7501 => {
                if is_program_status_query(payload) {
                    output.replies.push(PROGRAM_STATUS_REPLY.to_vec());
                    return None;
                }
                parse_program_status(payload).map(TerminalEvent::ProgramStatus)
            }
            _ => None,
        }
    }
}

fn split_osc(body: &[u8]) -> Option<(u32, &str)> {
    let separator = body.iter().position(|&byte| byte == b';')?;
    let code = std::str::from_utf8(&body[..separator]).ok()?.parse().ok()?;
    let payload = std::str::from_utf8(&body[separator + 1..]).ok()?;
    Some((code, payload))
}
