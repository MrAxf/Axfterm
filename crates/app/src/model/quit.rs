//! Salida de la app: guarda el historial de cada terminal, lo que hay que
//! reabrir en ella y la sesión; después cierra.
//!
//! Pedir las instantáneas es asíncrono (las sirve el hilo parser de cada
//! terminal) y limpiar y escribir es E/S: todo corre fuera del hilo de UI, con
//! un tope de tiempo para que la app no se quede colgada al salir.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use axf_agents::AgentSpec;
use axf_core::SnapshotRequest;
use axf_ui::gpui::Context;
use axf_workspace::{AgentResume, TabId, TerminalId, WindowState};

use super::AppModel;
use super::resume::ResolveJob;
use crate::history::{AgentContext, HistoryStore, clean};

/// Tope total de la preparación de la salida.
const QUIT_TIMEOUT: Duration = Duration::from_secs(2);

/// Lo que se recoge de una terminal viva al salir.
struct Capture {
    tab: TabId,
    terminal: TerminalId,
    running: bool,
    request: Option<SnapshotRequest>,
    agent: Option<AgentCapture>,
}

struct AgentCapture {
    spec: Arc<AgentSpec>,
    commands: Vec<String>,
    resume: AgentResume,
    job: Option<ResolveJob>,
}

/// Resultado por pestaña.
struct Outcome {
    tab: TabId,
    agent: Option<AgentResume>,
    pending_input: Option<String>,
}

impl AppModel {
    /// Prepara la salida y cierra la app al terminar. `window` es el estado
    /// de la ventana para la próxima apertura (`None` conserva el anterior).
    /// Llamadas repetidas mientras tanto no hacen nada.
    pub(crate) fn request_quit(&mut self, window: Option<WindowState>, cx: &mut Context<'_, Self>) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        if window.is_some() {
            self.workspace.set_window(window);
        }
        let history = self.history.clone();
        let resume_agents = self.config.agents.resume_on_restore;
        let captures: Vec<Capture> = self
            .workspace
            .tabs()
            .filter_map(|(tab, info)| {
                let view = self.terminal_view(info.terminal_id)?.read(cx);
                let running = view.is_running();
                let request = history
                    .is_enabled()
                    .then(|| view.request_snapshot())
                    .flatten();
                let agent = (running && resume_agents)
                    .then(|| self.agent_snapshot(tab))
                    .flatten()
                    .map(|(spec, resume, job)| AgentCapture {
                        commands: self.agent_commands(tab, &spec),
                        spec,
                        resume,
                        job,
                    });
                Some(Capture {
                    tab,
                    terminal: info.terminal_id,
                    running,
                    request,
                    agent,
                })
            })
            .collect();
        let keep: HashSet<TerminalId> = self
            .workspace
            .tabs()
            .map(|(_, tab)| tab.terminal_id)
            .collect();

        let (sender, receiver) = async_channel::bounded::<Option<Vec<Outcome>>>(2);
        let executor = cx.background_executor().clone();
        let done = sender.clone();
        executor
            .spawn(async move {
                let outcomes = prepare(captures, &history, &keep).await;
                let _ = done.send(Some(outcomes)).await;
            })
            .detach();
        let timer = executor.timer(QUIT_TIMEOUT);
        executor
            .spawn(async move {
                timer.await;
                let _ = sender.send(None).await;
            })
            .detach();

        cx.spawn(async move |this, cx| {
            let outcomes = receiver.recv().await.ok().flatten();
            let _ = this.update(cx, |model, cx| {
                match outcomes {
                    Some(outcomes) => model.apply_outcomes(outcomes),
                    None => tracing::warn!("la preparación de la salida agotó su tiempo"),
                }
                model.save_now();
                cx.quit();
            });
        })
        .detach();
    }

    fn apply_outcomes(&mut self, outcomes: Vec<Outcome>) {
        for outcome in outcomes {
            self.workspace.set_tab_agent(outcome.tab, outcome.agent);
            self.workspace
                .set_tab_pending_input(outcome.tab, outcome.pending_input);
        }
    }
}

/// Espera las instantáneas, busca la sesión de cada agente, limpia y guarda.
async fn prepare(
    captures: Vec<Capture>,
    history: &HistoryStore,
    keep: &HashSet<TerminalId>,
) -> Vec<Outcome> {
    let mut outcomes = Vec::with_capacity(captures.len());
    for capture in captures {
        let snapshot = match capture.request {
            Some(request) => request.wait().await,
            None => None,
        };
        let agent = capture.agent.map(|mut agent| {
            // Claude y Codex no informan de su sesión por la terminal: lo
            // que hay en disco manda sobre el id del argv.
            if let Some(job) = agent.job.take()
                && let Some(id) = job.run().session_id
            {
                agent.resume.session_id = Some(id);
            }
            agent
        });
        let mut pending_input = None;
        if let Some(snapshot) = snapshot {
            let context = agent.as_ref().map(|agent| AgentContext {
                spec: &agent.spec,
                commands: agent.commands.clone(),
            });
            let cleaned = clean(snapshot, context.as_ref());
            if capture.running {
                pending_input = cleaned.pending_input;
            }
            if let Err(error) = history.save(capture.terminal, &cleaned.snapshot) {
                tracing::warn!(terminal = %capture.terminal, "no se pudo guardar el historial: {error}");
            }
        }
        outcomes.push(Outcome {
            tab: capture.tab,
            agent: agent.map(|agent| agent.resume),
            pending_input,
        });
    }
    history.prune(keep);
    outcomes
}
