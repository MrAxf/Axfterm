//! Enviar un prompt a la TUI de un agente.
//!
//! El texto se pega y solo se pulsa Enter si aparece en pantalla: así no se
//! acepta a ciegas un menú («¿confías en esta carpeta?») ni se ejecuta el
//! prompt en el shell si el agente no llegó a abrirse.

use std::time::{Duration, Instant};

use axf_agents::AgentState;
use axf_ui::gpui::{AsyncApp, Context, WeakEntity};
use axf_workspace::TerminalId;

use super::AppModel;

/// Cada cuánto se mira si el prompt ya se ve.
const ECHO_POLL: Duration = Duration::from_millis(100);
/// Tope de espera a que el prompt se vea.
const ECHO_TIMEOUT: Duration = Duration::from_secs(5);
/// Pausa entre el texto y Enter: las TUI tratan un Enter pegado al texto como
/// parte del pegado.
const ENTER_DELAY: Duration = Duration::from_millis(250);
/// Caracteres del final del prompt que se buscan en pantalla.
const ECHO_CHARS: usize = 24;
/// Comienzo de la marca con la que los agentes resumen un pegado largo
/// (`[Pasted text #1 +10 lines]`, `[Paste #1 - 10 lines]`).
const PASTE_MARK: &str = "[Paste";

/// Por qué no se envió.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SubmitError {
    /// La terminal se cerró o no está en marcha.
    NotRunning,
    /// No hay un agente en la terminal.
    NoAgent {
        /// Pantalla.
        screen: String,
    },
    /// El agente pide algo al usuario.
    Blocked,
    /// El prompt no apareció en pantalla.
    NotAccepted {
        /// Pantalla.
        screen: String,
    },
}

impl AppModel {
    /// `true` si en la terminal hay un agente al que escribir.
    ///
    /// En WSL y SSH los procesos no se ven: sin OSC ni título que lo delaten
    /// vale que la aplicación ocupe la pantalla alternativa.
    pub(super) fn accepts_prompt(&self, terminal: TerminalId, cx: &Context<'_, Self>) -> bool {
        let Some(tab) = self.workspace.tab_for_terminal(terminal) else {
            return false;
        };
        if self.agent_alive(tab) {
            return true;
        }
        !self.sees_processes(tab)
            && self
                .terminal_view(terminal)
                .is_some_and(|view| view.read(cx).alt_screen())
    }
}

/// Pega `text` en el agente de `terminal`, comprueba que se ve y pulsa Enter.
pub(super) async fn submit(
    model: &WeakEntity<AppModel>,
    terminal: TerminalId,
    text: &str,
    cx: &mut AsyncApp,
) -> Result<(), SubmitError> {
    let before = screen(model, terminal, cx).await?;
    model
        .update(cx, |model, cx| {
            let view = model
                .terminal_view(terminal)
                .filter(|view| view.read(cx).is_running())
                .cloned()
                .ok_or(SubmitError::NotRunning)?;
            if !model.accepts_prompt(terminal, cx) {
                return Err(SubmitError::NoAgent {
                    screen: before.clone(),
                });
            }
            let state = model
                .workspace
                .tab_for_terminal(terminal)
                .and_then(|tab| model.agents.state(tab));
            if state == Some(AgentState::NeedsAttention) {
                return Err(SubmitError::Blocked);
            }
            view.update(cx, |view, cx| view.paste(text, cx));
            Ok(())
        })
        .map_err(|_| SubmitError::NotRunning)??;

    let started = Instant::now();
    loop {
        cx.background_executor().timer(ECHO_POLL).await;
        let after = screen(model, terminal, cx).await?;
        if echoed(&before, &after, text) {
            break;
        }
        if started.elapsed() >= ECHO_TIMEOUT {
            return Err(SubmitError::NotAccepted { screen: after });
        }
    }
    cx.background_executor().timer(ENTER_DELAY).await;
    model
        .update(cx, |model, cx| {
            let view = model
                .terminal_view(terminal)
                .ok_or(SubmitError::NotRunning)?;
            view.read(cx).write(b"\r");
            Ok(())
        })
        .map_err(|_| SubmitError::NotRunning)?
}

/// Texto visible de la terminal.
async fn screen(
    model: &WeakEntity<AppModel>,
    terminal: TerminalId,
    cx: &mut AsyncApp,
) -> Result<String, SubmitError> {
    let request = model
        .update(cx, |model, cx| {
            model
                .terminal_view(terminal)
                .and_then(|view| view.read(cx).request_text(None))
        })
        .ok()
        .flatten()
        .ok_or(SubmitError::NotRunning)?;
    request.wait().await.ok_or(SubmitError::NotRunning)
}

/// `true` si el final de `text`, o la marca de un pegado resumido, aparece en
/// `after` más veces que en `before`.
fn echoed(before: &str, after: &str, text: &str) -> bool {
    if after.matches(PASTE_MARK).count() > before.matches(PASTE_MARK).count() {
        return true;
    }
    let Some(last) = text.lines().map(compact).rfind(|line| !line.is_empty()) else {
        return false;
    };
    let skip = last.chars().count().saturating_sub(ECHO_CHARS);
    let tail: String = last.chars().skip(skip).collect();
    compact(after).matches(&tail).count() > compact(before).matches(&tail).count()
}

/// Sin espacios ni bordes de caja: la TUI parte el texto por donde quiere.
fn compact(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace() && !('\u{2500}'..='\u{257F}').contains(ch))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_the_prompt_even_wrapped_inside_a_box() {
        let before = "╭──────╮\n│ >    │\n╰──────╯";
        let after = "╭──────────────╮\n│ > arregla el │\n│   fallo del  │\n│   login      │\n╰──────────────╯";
        assert!(echoed(before, after, "arregla el fallo del login"));
        assert!(echoed(
            before,
            after,
            "línea previa\narregla el fallo del login\n"
        ));
        assert!(!echoed(before, before, "arregla el fallo del login"));
    }

    #[test]
    fn a_menu_or_an_old_prompt_does_not_count() {
        let menu = "¿Confías en esta carpeta?\n❯ 1. Sí\n  2. No";
        assert!(!echoed("", menu, "revisa el código"));
        let history = "> sigue\n● Hecho\n";
        assert!(!echoed(history, &format!("{history}> "), "sigue"));
        assert!(echoed(history, &format!("{history}> sigue"), "sigue"));
        assert!(!echoed("", "algo", "\n \n"));
    }

    #[test]
    fn a_collapsed_paste_counts_once() {
        let mark = "> [Pasted text #1 +10 lines]";
        assert!(echoed(">", mark, "a\nb\nc"));
        assert!(!echoed(mark, mark, "a\nb\nzzz"));
    }
}
