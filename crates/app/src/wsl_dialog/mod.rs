//! Diálogo «Añadir proyecto WSL»: elige la distro (de los perfiles WSL de la
//! config) y navega por sus carpetas con el explorador compartido
//! ([`FolderBrowser`]). Las lecturas de WSL corren en el executor de fondo y
//! la ruta se valida antes de añadirla.

mod fs;
mod render;

use std::sync::Arc;

use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Window,
};

use crate::folder_browser::{BrowserTexts, FolderBrowser, FolderBrowserEvent};
use fs::WslSource;

/// Textos del explorador dentro de una distro.
const TEXTS: BrowserTexts = BrowserTexts {
    starting: "Leyendo carpetas…",
    field_label: "Ruta dentro de la distro",
};

/// Resultado del diálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WslDialogEvent {
    /// Cerrar sin cambios.
    Cancel,
    /// Añadir el proyecto.
    Submit {
        /// Distro elegida.
        distro: String,
        /// Ruta POSIX canónica, ya validada.
        root: String,
    },
}

/// Vista del diálogo.
pub(crate) struct WslDialog {
    distros: Vec<String>,
    distro: usize,
    /// Explorador de la distro elegida.
    browser: Option<(Entity<FolderBrowser>, Subscription)>,
    focus: FocusHandle,
}

impl std::fmt::Debug for WslDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WslDialog")
            .field("distros", &self.distros)
            .field("distro", &self.distro)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WslDialogEvent> for WslDialog {}

impl Focusable for WslDialog {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WslDialog {
    pub(crate) fn new(
        distros: Vec<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut dialog = Self {
            distros,
            distro: 0,
            browser: None,
            focus: cx.focus_handle(),
        };
        if !dialog.distros.is_empty() {
            dialog.select_distro(0, window, cx);
        } else {
            window.focus(&dialog.focus, cx);
        }
        dialog
    }

    /// Cambia de distro: un explorador nuevo que empieza en su home.
    fn select_distro(&mut self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(distro) = self.distros.get(index).cloned() else {
            return;
        };
        self.distro = index;
        let source = Arc::new(WslSource::new(distro.clone()));
        let browser =
            cx.new(|cx| FolderBrowser::new(source, TEXTS, Some("/".to_owned()), window, cx));
        let subscription = cx.subscribe(&browser, move |_, _, event, cx| {
            let FolderBrowserEvent::Submit(root) = event;
            cx.emit(WslDialogEvent::Submit {
                distro: distro.clone(),
                root: root.clone(),
            });
        });
        self.browser = Some((browser, subscription));
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((browser, _)) = &self.browser {
            browser.update(cx, |browser, cx| browser.submit(cx));
        }
    }
}
