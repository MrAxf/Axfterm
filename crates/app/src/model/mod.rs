//! Modelo de la app: workspace + terminales vivas + agentes + config.
//!
//! Es una `Entity` compartida por todas las vistas. Las vistas leen de aquí y
//! piden cambios con métodos de alto nivel; cada cambio notifica a los
//! observadores y programa el guardado de la sesión.

mod agents;
mod askpass;
mod close;
mod commands;
mod containers;
mod control;
mod dock;
mod git;
mod launch_agent;
mod notices;
mod open_file;
mod open_link;
mod persist;
mod ports;
mod quit;
mod quota;
mod reload;
mod resume;
mod settings;
mod ssh;
#[cfg(feature = "studio")]
mod studio;
mod submit_prompt;
mod terminals;

use std::collections::{HashMap, HashSet};

use axf_config::{Config, ConfigPaths, Profile};
use axf_ui::gpui::{Context, EventEmitter};
use axf_ui::theme::ThemeCatalog;
use axf_workspace::{ProjectId, TabId, TerminalId, Workspace};

use crate::history::HistoryStore;

pub(crate) use agents::AgentHost;
use askpass::AskpassHost;
pub(crate) use askpass::{AskpassId, is_browse_tag};
pub(crate) use close::{CloseSummary, CloseTarget};
pub(crate) use commands::TabRequest;
use containers::ContainerCliTracker;
pub(crate) use containers::LifecycleCommand;
use control::ControlHost;
use git::GitHost;
pub(crate) use git::{BranchChoice, GitLoad};
pub(crate) use notices::{
    LiveNotice, LoggedNotice, Notice, NoticeAction, NoticeAgent, NoticeLog, NoticeTone,
};
use persist::Persist;
pub(crate) use ports::PortOwner;
use ports::ProcessDirectory;
use resume::ResumeTracker;
pub(crate) use settings::{SaveOutcome, SaveRequest};
pub(crate) use terminals::TerminalSlot;

/// Datos cargados antes de abrir la ventana (fuera de GPUI).
#[derive(Debug)]
pub(crate) struct Startup {
    pub(crate) config: Config,
    /// Texto de `config.toml` leído al arrancar (`None` si no existe).
    pub(crate) config_text: Option<String>,
    pub(crate) paths: ConfigPaths,
    pub(crate) themes: ThemeCatalog,
    pub(crate) workspace: Workspace,
    /// `false` si el archivo de sesión no debe sobrescribirse (versión futura).
    pub(crate) save_session: bool,
    pub(crate) warnings: Vec<String>,
    /// Historial de las terminales entre ejecuciones.
    pub(crate) history: HistoryStore,
    /// Carpetas recibidas por línea de comandos: se abren como proyectos.
    pub(crate) open_folders: Vec<std::path::PathBuf>,
}

/// Eventos para las vistas que necesitan la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelEvent {
    /// Dar foco de teclado a la terminal (creándola si hace falta).
    FocusTerminal(TerminalId),
    /// Lo visible no tiene terminal: quitar el teclado a la que lo tuviera,
    /// que puede seguir viva en un proyecto oculto.
    FocusWorkspace,
    /// El tema o las fuentes cambiaron: re-estilar terminales.
    AppearanceChanged,
    /// Se volvió a leer `config.toml` (`disk_text` / `disk_config`).
    ConfigFileChanged,
    /// Cerrar algo con terminales vivas: la ventana pide confirmación.
    ConfirmClose(CloseTarget),
    /// Hay una ruta que revelar en el explorador (`take_pending_reveal`).
    RevealPending,
    /// Abrir el panel Git con lo que tocó el agente de la pestaña.
    ShowAgentChanges(TabId),
    /// Se ha releído el estado git del proyecto, haya cambiado o no.
    GitRead(ProjectId),
    /// Volver a arrancar la terminal de la pestaña (botón «Reconectar»).
    RestartTab(TabId),
    /// `ssh` pide contraseña o passphrase: hay petición en `take_askpass`.
    AskpassPending,
    /// El `ssh` de esa petición ya no espera respuesta.
    AskpassGone(AskpassId),
}

/// Estado compartido de la ventana.
pub(crate) struct AppModel {
    /// Proyectos, paneles, pestañas y foco.
    pub(crate) workspace: Workspace,
    /// Última config válida.
    pub(crate) config: Config,
    /// Config del panel de ajustes en vista previa: manda en la apariencia
    /// mientras existe.
    pub(crate) preview: Option<Config>,
    /// Último texto leído o escrito de `config.toml`.
    pub(crate) disk_text: Option<String>,
    /// Config de `disk_text`, si es válida.
    pub(crate) disk_config: Option<Config>,
    /// Rutas de config, sesión y temas.
    pub(crate) paths: ConfigPaths,
    /// Temas disponibles.
    pub(crate) themes: ThemeCatalog,
    /// Terminales creadas (perezosas: una pestaña restaurada no arranca su
    /// shell hasta que se muestra).
    terminals: HashMap<TerminalId, TerminalSlot>,
    /// Detección de agentes.
    pub(crate) agents: AgentHost,
    /// Cuota de suscripción leída de disco, por agente.
    quotas: HashMap<axf_agents::AgentKind, axf_agents::Quota>,
    /// Avisos flotantes, el más reciente primero.
    pub(crate) notices: Vec<LiveNotice>,
    /// La cuenta atrás de los avisos flotantes está en pausa.
    notices_paused: bool,
    /// Hay una tarea que hace caducar los avisos flotantes.
    notice_ticker: bool,
    /// Historial de avisos para el popover de notificaciones.
    pub(crate) notice_log: NoticeLog,
    /// Último error de recarga de `config.toml` (se conserva la config válida).
    pub(crate) config_error: Option<String>,
    persist: Persist,
    /// Carpetas pendientes de abrir cuando exista la ventana.
    pending_folders: Vec<std::path::PathBuf>,
    /// Pestañas cuya shell ejecutaba algún programa en el último escaneo de
    /// procesos; decide si cerrarlas pide confirmación.
    busy_tabs: HashSet<TabId>,
    /// CLIs de contenedores vistos bajo las pestañas: atribuyen cada
    /// contenedor nuevo al proyecto desde el que se ejecutó.
    container_cli: ContainerCliTracker,
    /// Procesos del último escaneo: atribuyen cada puerto en escucha a su
    /// pestaña o proyecto.
    processes: ProcessDirectory,
    /// Estado git de cada proyecto y fotos de los agentes.
    git: GitHost,
    /// Historial guardado de las terminales.
    history: HistoryStore,
    /// Terminales restauradas de la sesión que aún pueden tener historial.
    restorable: HashSet<TerminalId>,
    /// Línea con la que Axfterm lanzó el agente de cada pestaña.
    launched: HashMap<TabId, String>,
    /// Agentes que reabrir al arrancar.
    resume: ResumeTracker,
    /// Login SSH con modal.
    askpass: AskpassHost,
    /// Control desde las terminales con `axf`.
    control: ControlHost,
    /// La salida está en marcha.
    quitting: bool,
    /// Ruta de un enlace que el explorador debe revelar.
    pending_reveal: Option<(axf_workspace::ProjectId, String)>,
    /// Studio: shells de la demo en las que se escribe algo.
    #[cfg(feature = "studio")]
    studio_shells: Vec<axf_workspace::TabId>,
}

impl std::fmt::Debug for AppModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppModel")
            .field("tabs", &self.workspace.tab_count())
            .field("terminals", &self.terminals.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ModelEvent> for AppModel {}

impl AppModel {
    /// Construye el modelo y arranca sus tareas de fondo.
    pub(crate) fn new(startup: Startup, cx: &mut Context<'_, Self>) -> Self {
        let agents = AgentHost::new(&startup.config);
        let restorable = if startup.history.is_enabled() {
            startup
                .workspace
                .tabs()
                .map(|(_, tab)| tab.terminal_id)
                .collect()
        } else {
            HashSet::new()
        };
        let disk_config = startup.config_text.as_deref().and_then(|text| {
            axf_config::parse_str(text, &startup.paths.config.display().to_string()).ok()
        });
        let mut model = Self {
            workspace: startup.workspace,
            config: startup.config,
            preview: None,
            disk_text: startup.config_text,
            disk_config,
            paths: startup.paths,
            themes: startup.themes,
            terminals: HashMap::new(),
            agents,
            quotas: HashMap::new(),
            notices: Vec::new(),
            notices_paused: false,
            notice_ticker: false,
            notice_log: NoticeLog::default(),
            config_error: None,
            persist: Persist::new(startup.save_session),
            pending_folders: startup.open_folders,
            busy_tabs: HashSet::new(),
            container_cli: ContainerCliTracker::default(),
            processes: ProcessDirectory::default(),
            git: GitHost::default(),
            history: startup.history,
            restorable,
            launched: HashMap::new(),
            resume: ResumeTracker::default(),
            askpass: AskpassHost::default(),
            control: ControlHost::default(),
            quitting: false,
            pending_reveal: None,
            #[cfg(feature = "studio")]
            studio_shells: Vec::new(),
        };
        for warning in startup.warnings {
            model.notify_warning(warning, cx);
        }
        model.start_agent_scanner(cx);
        model.start_quota_refresh(cx);
        model.watch_config(cx);
        model.start_git(cx);
        model.start_askpass(cx);
        model
    }

    /// Perfil por id, o el global por defecto.
    pub(crate) fn profile_or_default(
        &self,
        id: Option<&axf_config::ProfileId>,
    ) -> Option<&Profile> {
        id.and_then(|id| self.profile(id))
            .or_else(|| self.config.default_profile())
    }

    /// Primer foco tras abrir la ventana: abre las carpetas recibidas, o la
    /// terminal restaurada, o una nueva si ninguna lo está. Sin proyectos no
    /// abre nada: la bienvenida invita a añadir el primero.
    pub(crate) fn start(&mut self, window: &mut axf_ui::gpui::Window, cx: &mut Context<'_, Self>) {
        // Antes de crear terminales: cada una lleva su token.
        self.start_control(window, cx);
        let folders = std::mem::take(&mut self.pending_folders);
        let opened = !folders.is_empty();
        for folder in folders {
            self.add_local_project(folder, window, cx);
        }
        if opened {
            return;
        }
        match self.workspace.focused().tab {
            Some(tab) => self.activate_tab(tab, window, cx),
            None if self.workspace.tab_count() == 0
                && self.workspace.current_project().is_some() =>
            {
                self.new_tab(None, None, None, window, cx);
            }
            None => cx.emit(ModelEvent::FocusWorkspace),
        }
    }

    /// Marca un cambio: repinta a los observadores y programa el guardado.
    pub(crate) fn changed(&mut self, cx: &mut Context<'_, Self>) {
        self.schedule_save(cx);
        cx.notify();
    }
}
