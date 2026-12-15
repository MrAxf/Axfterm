//! Login SSH con modal: servidor askpass, tokens por pestaña y cola de
//! peticiones.
//!
//! Cada arranque de una pestaña SSH registra un token nuevo y fija en su
//! entorno `SSH_ASKPASS` (este mismo ejecutable) y `SSH_ASKPASS_REQUIRE=force`:
//! `ssh` pide así contraseña, passphrase y confirmación de host a Axfterm, que
//! las muestra en un modal. La respuesta se envía y se suelta; nunca se
//! guarda, así que cada sesión nueva vuelve a preguntar.
//!
//! Las sesiones que exploran carpetas remotas (diálogo de proyecto SSH) no
//! son pestañas: usan etiquetas de un rango propio ([`BROWSE_TAG_BASE`]) y
//! viven lo que su dueño (un `Weak<()>`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};

use axf_askpass::{AskpassEvent, AskpassRequest, AskpassServer, RequestId};
use axf_ui::gpui::Context;
use axf_workspace::TabId;

use super::{AppModel, ModelEvent};

/// Primera etiqueta de exploración: muy por encima de cualquier `TabId`.
const BROWSE_TAG_BASE: u64 = 1 << 63;

/// Sesión de exploración con token vigente.
#[derive(Debug)]
struct BrowseOwner {
    /// Destino para el título del modal (`deploy@prod:2222`).
    label: String,
    alive: Weak<()>,
}

/// Estado del askpass de la ventana.
#[derive(Debug, Default)]
pub(crate) struct AskpassHost {
    /// `None` si el canal no pudo crearse: los prompts quedan en la terminal.
    server: Option<AskpassServer>,
    /// Pestañas con token vigente.
    tabs: HashSet<TabId>,
    /// Sesiones de exploración con token vigente, por etiqueta.
    browse: HashMap<u64, BrowseOwner>,
    next_browse: u64,
    /// Peticiones a la espera del modal, en orden de llegada.
    queue: VecDeque<AskpassRequest>,
}

/// `true` si la etiqueta es de una sesión de exploración, no de una pestaña.
pub(crate) fn is_browse_tag(tag: u64) -> bool {
    tag >= BROWSE_TAG_BASE
}

impl AppModel {
    /// Arranca el servidor y atiende sus eventos.
    pub(super) fn start_askpass(&mut self, cx: &mut Context<'_, Self>) {
        let server = match AskpassServer::start() {
            Ok(server) => server,
            Err(error) => {
                tracing::warn!("{error}; los prompts de ssh se responderán en la terminal");
                return;
            }
        };
        let events = server.events();
        self.askpass.server = Some(server);
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |model, cx| model.on_askpass(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// Variables que llevan los prompts de `ssh` de la pestaña al modal.
    /// Registra un token nuevo y retira el anterior de la pestaña.
    pub(super) fn askpass_env(&mut self, tab: TabId) -> Vec<(String, String)> {
        let env = self.register_askpass(tab.get());
        if !env.is_empty() {
            self.askpass.tabs.insert(tab);
        }
        env
    }

    /// Entorno askpass para una sesión que explora carpetas de `label`. El
    /// token vive mientras viva el `Arc` devuelto.
    pub(crate) fn askpass_browse_env(&mut self, label: String) -> (Vec<(String, String)>, Arc<()>) {
        self.prune_askpass();
        let alive = Arc::new(());
        let tag = BROWSE_TAG_BASE + self.askpass.next_browse;
        self.askpass.next_browse = self.askpass.next_browse.wrapping_add(1) % BROWSE_TAG_BASE;
        let env = self.register_askpass(tag);
        if !env.is_empty() {
            self.askpass.browse.insert(
                tag,
                BrowseOwner {
                    label,
                    alive: Arc::downgrade(&alive),
                },
            );
        }
        (env, alive)
    }

    /// Registra un token nuevo para `tag` (retirando el anterior) y devuelve
    /// el entorno que lleva a `ssh` hasta el modal.
    fn register_askpass(&mut self, tag: u64) -> Vec<(String, String)> {
        let Some(server) = &self.askpass.server else {
            return Vec::new();
        };
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                tracing::warn!("askpass sin ejecutable propio: {error}");
                return Vec::new();
            }
        };
        server.unregister(tag);
        let token = match server.register(tag) {
            Ok(token) => token,
            Err(error) => {
                tracing::warn!("{error}");
                return Vec::new();
            }
        };
        vec![
            ("SSH_ASKPASS".to_owned(), exe.to_string_lossy().into_owned()),
            ("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned()),
            (
                axf_askpass::ENDPOINT_ENV.to_owned(),
                server.endpoint().to_owned(),
            ),
            (axf_askpass::TOKEN_ENV.to_owned(), token.as_str().to_owned()),
        ]
    }

    /// Retira los tokens de pestañas que ya no existen y cancela sus
    /// peticiones.
    pub(super) fn prune_askpass(&mut self) {
        let gone: Vec<TabId> = self
            .askpass
            .tabs
            .iter()
            .copied()
            .filter(|tab| self.workspace.tab(*tab).is_none())
            .collect();
        for tab in gone {
            self.askpass.tabs.remove(&tab);
            if let Some(server) = &self.askpass.server {
                server.unregister(tab.get());
            }
        }
        let ended: Vec<u64> = self
            .askpass
            .browse
            .iter()
            .filter(|(_, owner)| owner.alive.strong_count() == 0)
            .map(|(tag, _)| *tag)
            .collect();
        for tag in ended {
            self.askpass.browse.remove(&tag);
            if let Some(server) = &self.askpass.server {
                server.unregister(tag);
            }
        }
        let (keep, drop): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut self.askpass.queue)
            .into_iter()
            .partition(|request| self.askpass_owner_alive(request.tag));
        self.askpass.queue = keep;
        for request in drop {
            request.cancel();
        }
    }

    fn on_askpass(&mut self, event: AskpassEvent, cx: &mut Context<'_, Self>) {
        match event {
            AskpassEvent::Request(request) => {
                if !self.askpass_owner_alive(request.tag) {
                    request.cancel();
                    return;
                }
                self.askpass.queue.push_back(request);
                cx.emit(ModelEvent::AskpassPending);
            }
            AskpassEvent::Gone(id) => {
                self.askpass.queue.retain(|request| request.id != id);
                cx.emit(ModelEvent::AskpassGone(id));
            }
        }
    }

    /// Siguiente petición para el modal.
    pub(crate) fn take_askpass(&mut self) -> Option<AskpassRequest> {
        self.askpass.queue.pop_front()
    }

    /// La pestaña o la sesión de exploración que pide sigue viva.
    fn askpass_owner_alive(&self, tag: u64) -> bool {
        if is_browse_tag(tag) {
            self.askpass
                .browse
                .get(&tag)
                .is_some_and(|owner| owner.alive.strong_count() > 0)
        } else {
            self.workspace.tab(TabId::new(tag)).is_some()
        }
    }

    /// Nombre del host que pide la respuesta (para el título del modal).
    pub(crate) fn askpass_host(&self, tag: u64) -> Option<String> {
        if is_browse_tag(tag) {
            return self
                .askpass
                .browse
                .get(&tag)
                .map(|owner| owner.label.clone());
        }
        let tab = self.workspace.tab(TabId::new(tag))?;
        self.workspace
            .project(tab.project_id)
            .and_then(|project| project.host.ssh_profile())
            .and_then(|profile| self.ssh_target_label(profile))
            .or_else(|| self.ssh_target_label(&tab.profile_id))
    }
}

/// Id de la petición para comparar con [`ModelEvent::AskpassGone`].
pub(crate) type AskpassId = RequestId;
