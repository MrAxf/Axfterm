//! Diálogo «Añadir proyecto WSL»: elige la distro (de los perfiles WSL de la
//! config) y navega por sus carpetas con el explorador compartido
//! ([`FolderBrowser`]). Las lecturas de WSL corren en el executor de fondo y
//! la ruta se valida antes de añadirla.

mod fs;
mod render;

use std::rc::Rc;
use std::sync::Arc;

use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Window,
};

use crate::folder_browser::{BrowserTexts, FolderBrowser, FolderBrowserEvent, FolderSource};
use fs::WslSource;

/// Textos del explorador dentro de una distro.
const TEXTS: BrowserTexts = BrowserTexts {
    starting: "Abriendo la distro…",
    starting_detail: Some("Si estaba parada, WSL tarda unos segundos en arrancarla."),
    unavailable: "No se pudo abrir la distro",
    field_label: "Ruta dentro de la distro",
};

/// Icono de cada distro según su nombre (fragmento en minúsculas); el resto
/// usa el pingüino genérico.
const DISTRO_ICONS: &[(&str, &str)] = &[
    ("ubuntu", axf_ui::icons::BRAND_UBUNTU),
    ("debian", axf_ui::icons::BRAND_DEBIAN),
];

/// Icono de la distro `name`.
fn distro_icon(name: &str) -> &'static str {
    let name = name.to_lowercase();
    DISTRO_ICONS
        .iter()
        .find(|(fragment, _)| name.contains(fragment))
        .map_or(axf_ui::icons::BRAND_LINUX, |(_, icon)| icon)
}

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

/// Abre la fuente de carpetas de una distro.
type SourceFactory = Rc<dyn Fn(&str) -> Arc<dyn FolderSource>>;

/// Vista del diálogo.
pub(crate) struct WslDialog {
    distros: Vec<String>,
    sources: SourceFactory,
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
        let sources: SourceFactory = Rc::new(|distro: &str| {
            let source: Arc<dyn FolderSource> = Arc::new(WslSource::new(distro.to_owned()));
            source
        });
        Self::build(distros, sources, window, cx)
    }

    /// Diálogo sobre carpetas de muestra, sin lanzar `wsl.exe`.
    #[cfg(feature = "studio")]
    pub(crate) fn with_source(
        distros: Vec<String>,
        source: Arc<dyn FolderSource>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        Self::build(distros, Rc::new(move |_| source.clone()), window, cx)
    }

    fn build(
        distros: Vec<String>,
        sources: SourceFactory,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut dialog = Self {
            distros,
            sources,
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
        let source = (self.sources)(&distro);
        let root_name = distro.clone();
        let browser = cx.new(|cx| {
            FolderBrowser::new(source, TEXTS, root_name, Some("/".to_owned()), window, cx)
        });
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

    /// Alt+←/→: la distro anterior o la siguiente.
    fn cycle_distro(&mut self, delta: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let len = self.distros.len() as isize;
        if len < 2 {
            return;
        }
        let next = (self.distro as isize + delta).rem_euclid(len) as usize;
        self.select_distro(next, window, cx);
        if let Some((browser, _)) = &self.browser {
            browser.update(cx, |browser, cx| browser.focus_input(window, cx));
        }
    }

    fn submit(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((browser, _)) = &self.browser {
            browser.update(cx, |browser, cx| browser.submit(cx));
        }
    }
}
