//! Diálogo «Añadir proyecto SSH», en dos pasos:
//!
//! 1. **Perfil**: los perfiles SSH guardados y, en la última fila, «Nuevo
//!    perfil SSH…» (abre el asistente). ↑/↓ eligen y Enter sigue.
//! 2. **Carpeta**: conecta con el perfil (contraseña o passphrase en el
//!    modal de login) y navega por las carpetas remotas con el explorador
//!    compartido. Esc vuelve al paso 1 y corta la conexión.
//!
//! Varios proyectos pueden compartir perfil.

mod remote;
mod render;

use std::rc::Rc;
use std::sync::Arc;

use axf_config::ProfileId;
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription,
    Window,
};

use crate::folder_browser::{BrowserTexts, FolderBrowser, FolderBrowserEvent, FolderSource};
pub(crate) use remote::SshSource;

/// Textos del explorador remoto.
const TEXTS: BrowserTexts = BrowserTexts {
    starting: "Conectando…",
    starting_detail: Some("Si hace falta, te pedirá la contraseña o la passphrase."),
    unavailable: "No se pudo conectar",
    field_label: "Carpeta remota",
};

/// Abre la sesión que explora las carpetas de un perfil (`None` si el
/// perfil ya no es SSH). La sesión conecta en su primera lectura.
pub(crate) type SourceFactory = Rc<dyn Fn(&ProfileId, &mut App) -> Option<Arc<dyn FolderSource>>>;

/// Resultado del diálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SshDialogEvent {
    /// Cerrar sin cambios.
    Cancel,
    /// Añadir el proyecto.
    Submit {
        /// Perfil SSH.
        profile: ProfileId,
        /// Carpeta remota absoluta y canónica, ya comprobada.
        root: String,
    },
    /// Crear un perfil con el asistente.
    NewProfile,
}

/// Perfil SSH que se ofrece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SshChoice {
    /// Id del perfil.
    pub(crate) id: ProfileId,
    /// Nombre visible.
    pub(crate) name: String,
    /// Destino (`user@host:puerto`).
    pub(crate) detail: String,
}

/// Explorador abierto sobre un perfil (paso 2).
struct Browsing {
    choice: SshChoice,
    browser: Entity<FolderBrowser>,
    _subscription: Subscription,
}

/// Vista del diálogo.
pub(crate) struct SshDialog {
    hosts: Vec<SshChoice>,
    selected: usize,
    sources: SourceFactory,
    browsing: Option<Browsing>,
    error: Option<String>,
    focus: FocusHandle,
}

impl std::fmt::Debug for SshDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshDialog")
            .field("hosts", &self.hosts.len())
            .field("selected", &self.selected)
            .field("browsing", &self.browsing.is_some())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SshDialogEvent> for SshDialog {}

impl Focusable for SshDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SshDialog {
    /// Diálogo sobre los perfiles dados con `selected` elegido si está. Con
    /// `browse`, empieza ya explorando ese perfil (al volver del asistente).
    pub(crate) fn new(
        hosts: Vec<SshChoice>,
        selected: Option<&ProfileId>,
        browse: bool,
        sources: SourceFactory,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let found = selected.and_then(|id| hosts.iter().position(|host| &host.id == id));
        let mut dialog = Self {
            hosts,
            selected: found.unwrap_or(0),
            sources,
            browsing: None,
            error: None,
            focus: cx.focus_handle(),
        };
        window.focus(&dialog.focus, cx);
        if browse && found.is_some() {
            dialog.accept(window, cx);
        }
        dialog
    }

    fn select(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.browsing.is_some() {
            return;
        }
        // La última fila es «Nuevo perfil SSH…».
        let len = self.hosts.len() as isize + 1;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        cx.notify();
    }

    /// Paso 1 → 2 con el perfil elegido, o el asistente en la última fila.
    fn accept(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        // Enter en el campo del explorador también sube hasta aquí.
        if self.browsing.is_some() {
            return;
        }
        let Some(choice) = self.hosts.get(self.selected).cloned() else {
            cx.emit(SshDialogEvent::NewProfile);
            return;
        };
        let Some(source) = (self.sources)(&choice.id, cx) else {
            self.error = Some(format!("«{}» ya no es un perfil SSH.", choice.name));
            cx.notify();
            return;
        };
        self.error = None;
        let root_name = choice.id.to_string();
        let browser = cx.new(|cx| FolderBrowser::new(source, TEXTS, root_name, None, window, cx));
        let profile = choice.id.clone();
        let subscription = cx.subscribe(&browser, move |_, _, event, cx| {
            let FolderBrowserEvent::Submit(root) = event;
            cx.emit(SshDialogEvent::Submit {
                profile: profile.clone(),
                root: root.clone(),
            });
        });
        self.browsing = Some(Browsing {
            choice,
            browser,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Esc: del paso 2 vuelve a la lista (soltar el explorador corta la
    /// conexión); en el paso 1 cierra.
    fn back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.browsing.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            cx.emit(SshDialogEvent::Cancel);
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match &self.browsing {
            Some(browsing) => browsing
                .browser
                .update(cx, |browser, cx| browser.submit(cx)),
            None => self.accept(window, cx),
        }
    }
}

impl SshDialog {
    /// Devuelve el foco al diálogo (al cerrarse el modal de login): al campo
    /// del explorador si se está explorando.
    pub(crate) fn restore_focus(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match &self.browsing {
            Some(browsing) => browsing
                .browser
                .update(cx, |browser, cx| browser.focus_input(window, cx)),
            None => window.focus(&self.focus, cx),
        }
    }
}
