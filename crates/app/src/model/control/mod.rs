//! Control de la ventana desde sus terminales con el CLI `axf`.
//!
//! El servidor (`axf_control`) entrega cada petición en el hilo de UI y aquí
//! se despacha: [`queries`] lee el estado, [`terminals`] abre, escribe y
//! cierra terminales, y [`agents`] lanza agentes y les envía prompts. Lo que
//! se crea nace en segundo plano salvo que se pida el foco.

mod agents;
mod queries;
mod terminals;

use std::collections::HashSet;

use axf_config::Profile;
use axf_control::protocol::parse_id;
use axf_control::{Answer, Call, ControlRequest, ControlServer, ErrorCode, Failure};
use axf_core::SpawnSpec;
use axf_ui::gpui::{Context, Window};
use axf_workspace::{Tab, TabId};

use super::AppModel;
use crate::spawn_plan;

/// Nombre del ejecutable del CLI, junto al de la app.
const CLI_BINARY: &str = if cfg!(windows) { "axf.exe" } else { "axf" };

/// Resultado de una operación.
type Outcome = Result<Answer, Failure>;

/// Estado del canal de control.
#[derive(Debug, Default)]
pub(super) struct ControlHost {
    /// `None` si está desactivado o no pudo arrancar.
    running: Option<Running>,
    /// Pestañas con token vigente.
    tabs: HashSet<TabId>,
    /// Escaneos de procesos aplicados.
    scans: u64,
}

#[derive(Debug)]
struct Running {
    server: ControlServer,
    cli: std::path::PathBuf,
}

impl ControlHost {
    /// Anota un escaneo de procesos: el cliente sabe así si `busy` es fresco.
    pub(super) fn note_scan(&mut self) {
        self.scans += 1;
    }
}

impl AppModel {
    /// Arranca el canal y atiende sus peticiones.
    pub(super) fn start_control(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.config.control.enabled || self.control.running.is_some() {
            return;
        }
        let cli = match std::env::current_exe() {
            Ok(exe) => exe.with_file_name(CLI_BINARY),
            Err(error) => {
                tracing::warn!("control sin ejecutable propio: {error}");
                return;
            }
        };
        if !cli.is_file() {
            tracing::warn!("no está {CLI_BINARY} junto a la app: sin control desde terminales");
            return;
        }
        let server = match ControlServer::start() {
            Ok(server) => server,
            Err(error) => {
                tracing::warn!("sin control desde terminales: {error}");
                return;
            }
        };
        let requests = server.requests();
        self.control.running = Some(Running { server, cli });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(request) = requests.recv().await {
                if this
                    .update_in(cx, |model, window, cx| {
                        model.on_control(request, window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// Prepara el entorno de control de una pestaña que va a arrancar, con un
    /// token nuevo. Una pestaña SSH no lo recibe: allí no hay canal.
    pub(super) fn add_control_env(
        &mut self,
        spec: &mut SpawnSpec,
        tab_id: TabId,
        tab: &Tab,
        profile: &Profile,
    ) {
        spec.env_remove = axf_control::ALL_ENV.map(str::to_owned).to_vec();
        let Some(running) = &self.control.running else {
            return;
        };
        running.server.unregister(tab_id.get());
        if profile.ssh_host().is_some() {
            return;
        }
        let token = match running.server.register(tab_id.get()) {
            Ok(token) => token,
            Err(error) => {
                tracing::warn!("pestaña sin control: {error}");
                return;
            }
        };
        let vars = [
            (axf_control::ENV_FLAG, "1".to_owned()),
            (axf_control::TAB_ENV, axf_control::tab_id(tab_id.get())),
            (
                axf_control::PROJECT_ENV,
                axf_control::project_id(tab.project_id.get()),
            ),
            (
                axf_control::ENDPOINT_ENV,
                running.server.endpoint().to_owned(),
            ),
            (axf_control::TOKEN_ENV, token.as_str().to_owned()),
            (
                axf_control::CLI_ENV,
                running.cli.to_string_lossy().into_owned(),
            ),
        ]
        .map(|(name, value)| (name.to_owned(), value));
        spec.path_append
            .extend(running.cli.parent().map(std::path::Path::to_path_buf));
        spawn_plan::add_control_env(spec, vars.to_vec(), profile.wsl_distro().is_some());
        self.control.tabs.insert(tab_id);
    }

    /// Retira los tokens de las pestañas que ya no existen.
    pub(super) fn prune_control(&mut self) {
        let workspace = &self.workspace;
        let running = &self.control.running;
        self.control.tabs.retain(|tab| {
            let alive = workspace.tab(*tab).is_some();
            if !alive && let Some(running) = running {
                running.server.unregister(tab.get());
            }
            alive
        });
    }

    fn on_control(
        &mut self,
        request: ControlRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let ControlRequest {
            caller,
            call,
            responder,
        } = request;
        let caller = TabId::new(caller);
        if self.quitting || self.workspace.tab(caller).is_none() {
            responder.send(Err(Failure::new(
                ErrorCode::Unavailable,
                "Axfterm o esta terminal se están cerrando.",
            )));
            return;
        }
        // Las que esperan a una terminal responden desde su propia tarea.
        let result = match call {
            Call::Status => self.control_status(caller),
            Call::ProjectList => Ok(Answer::Projects(self.control_projects())),
            Call::TerminalList { project } => self.control_terminals(caller, project, cx),
            Call::TerminalGet { id } => self
                .control_tab(caller, id.as_deref())
                .and_then(|tab| self.control_terminal(caller, tab, cx)),
            Call::TerminalOpen { id } => self.control_open(caller, &id, window, cx),
            Call::TerminalNew(new) => self.control_new(caller, new, window, cx),
            Call::TerminalClose { id, force } => self.control_close(caller, &id, force, window, cx),
            Call::AgentKinds => Ok(Answer::Kinds(self.control_kinds())),
            Call::TerminalRun { id, command } => {
                return self.control_run(caller, &id, &command, responder, window, cx);
            }
            Call::TerminalSend { id, text, keys } => {
                let input = terminals::Input { text, keys };
                return self.control_send(caller, &id, input, responder, window, cx);
            }
            Call::TerminalRead { id, lines } => {
                return self.control_read(caller, id.as_deref(), lines, responder, cx);
            }
            Call::AgentStart(new) => {
                return self.control_start_agent(caller, new, responder, window, cx);
            }
            Call::AgentPrompt { id, text } => {
                return self.control_prompt(caller, &id, &text, responder, cx);
            }
        };
        responder.send(result);
    }

    /// Pestaña por su id público; `None` es la de quien llama.
    fn control_tab(&self, caller: TabId, id: Option<&str>) -> Result<TabId, Failure> {
        let Some(id) = id else {
            return Ok(caller);
        };
        parse_id('t', id)
            .map(TabId::new)
            .filter(|tab| self.workspace.tab(*tab).is_some())
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::UnknownTerminal,
                    format!("No existe la terminal «{id}». Mira `axf terminal list`."),
                )
            })
    }
}
