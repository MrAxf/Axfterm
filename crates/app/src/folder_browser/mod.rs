//! Explorador de carpetas POSIX con el teclado, para elegir la raíz de un
//! proyecto remoto (WSL o SSH).
//!
//! El campo contiene una ruta: la carpeta hasta la última `/` se lista y el
//! resto filtra sus subcarpetas. ↑/↓ eligen, Tab (o Enter con filtro) entra
//! en la carpeta elegida, Alt+↑ sube y Enter sin filtro añade la carpeta
//! actual; Ctrl+Enter añade exactamente lo escrito. Las lecturas pasan por un
//! [`FolderSource`] y corren en el executor de fondo; la ruta se valida antes
//! de emitir [`FolderBrowserEvent::Submit`].
//!
//! Esc no se atiende aquí: sube al diálogo que contiene el explorador.

pub(crate) mod path;
mod render;
mod source;

use std::collections::HashMap;
use std::sync::Arc;

use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy,
    UniformListScrollHandle, Window,
};

use path::{Match, Query};
pub(crate) use source::{FolderSource, finish_names};

/// Eventos hacia el diálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FolderBrowserEvent {
    /// Carpeta elegida: ruta absoluta canónica, ya validada.
    Submit(String),
}

/// Textos que dependen de dónde se explora.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BrowserTexts {
    /// Mientras se resuelve el home («Conectando…»).
    pub(crate) starting: &'static str,
    /// Aclaración bajo `starting` (que puede pedir contraseña).
    pub(crate) starting_detail: Option<&'static str>,
    /// Título del aviso si no se pudo empezar («No se pudo conectar»).
    pub(crate) unavailable: &'static str,
    /// Nombre accesible del campo de ruta.
    pub(crate) field_label: &'static str,
}

/// Contenido de la carpeta que se está mostrando.
#[derive(Clone, Debug)]
enum Listing {
    /// Aún sin carpeta (resolviendo el home).
    Idle,
    /// No se pudo empezar (conexión rechazada, distro caída…).
    Unavailable(String),
    /// Leyendo `dir`.
    Loading(String),
    /// Subcarpetas de `dir`.
    Ready(String, Vec<String>),
    /// No se pudo leer `dir`.
    Failed(String, String),
}

impl Listing {
    fn dir(&self) -> Option<&str> {
        match self {
            Self::Idle | Self::Unavailable(_) => None,
            Self::Loading(dir) | Self::Ready(dir, _) | Self::Failed(dir, _) => Some(dir),
        }
    }

    fn entries(&self) -> &[String] {
        match self {
            Self::Ready(_, entries) => entries,
            _ => &[],
        }
    }
}

/// Estado de la conexión con la máquina que se explora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Connection {
    /// Resolviendo el home (conectando).
    Starting,
    /// Hay carpeta de partida.
    Ready,
    /// No se pudo empezar.
    Unavailable,
}

/// Vista del explorador.
pub(crate) struct FolderBrowser {
    source: Arc<dyn FolderSource>,
    texts: BrowserTexts,
    /// Nombre que se propone si se añade la raíz `/` (distro o perfil).
    root_name: String,
    /// Carpeta en la que empezar si el home no se puede leer (`None`: sin
    /// home no hay explorador y se ofrece reintentar).
    fallback: Option<String>,
    input: Entity<InputState>,
    /// Home de la máquina, cuando ya se conoce.
    home: Option<String>,
    query: Query,
    listing: Listing,
    /// Lecturas ya hechas, por carpeta.
    cache: HashMap<String, Result<Vec<String>, String>>,
    matches: Vec<Match>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// Invalida respuestas de fondo de un arranque anterior.
    generation: u64,
    /// Validando la ruta antes de emitirla.
    submitting: bool,
    /// Ya hay carpeta de partida (home o respaldo).
    started: bool,
    error: Option<String>,
    focus: FocusHandle,
}

impl std::fmt::Debug for FolderBrowser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FolderBrowser")
            .field("query", &self.query)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<FolderBrowserEvent> for FolderBrowser {}

impl Focusable for FolderBrowser {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for FolderBrowser {
    fn drop(&mut self) {
        // Corta la conexión aunque haya una lectura en curso.
        self.source.shutdown();
    }
}

impl FolderBrowser {
    /// Explorador sobre `source`. Empieza resolviendo el home.
    pub(crate) fn new(
        source: Arc<dyn FolderSource>,
        texts: BrowserTexts,
        root_name: String,
        fallback: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("~/proyecto"));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.refresh(cx),
            InputEvent::PressEnter { secondary, .. } => this.enter(*secondary, window, cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let mut browser = Self {
            source,
            texts,
            root_name,
            fallback,
            input,
            home: None,
            query: path::parse("/", None),
            listing: Listing::Idle,
            cache: HashMap::new(),
            matches: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            submitting: false,
            started: false,
            error: None,
            focus: cx.focus_handle(),
        };
        browser.start(window, cx);
        browser
    }

    /// Enfoca el campo de ruta.
    pub(crate) fn focus_input(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Ruta que se añadiría, para el tooltip del botón.
    pub(crate) fn target_display(&self) -> String {
        path::display(&self.query.target(), self.home.as_deref())
    }

    /// Nombre que se propondría para el proyecto (como `Project::suggested_name`).
    pub(crate) fn target_name(&self) -> String {
        path::last_segment(&self.query.target()).unwrap_or_else(|| self.root_name.clone())
    }

    /// Estado de la conexión, para la cabecera del diálogo.
    pub(crate) fn connection(&self) -> Connection {
        match self.listing {
            _ if self.started => Connection::Ready,
            Listing::Unavailable(_) => Connection::Unavailable,
            _ => Connection::Starting,
        }
    }

    /// Validando la ruta.
    pub(crate) fn is_submitting(&self) -> bool {
        self.submitting
    }

    /// Hay carpeta sobre la que trabajar (el home se resolvió o hay respaldo).
    pub(crate) fn is_ready(&self) -> bool {
        self.started
    }

    /// Resuelve el home (conectando si hace falta) y lo lista.
    fn start(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.home = None;
        self.started = false;
        self.cache.clear();
        self.listing = Listing::Idle;
        self.matches.clear();
        self.error = None;
        self.submitting = false;
        let generation = self.generation;
        let source = self.source.clone();
        cx.spawn_in(window, async move |this, cx| {
            let home = cx
                .background_executor()
                .spawn(async move { source.home() })
                .await;
            this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                let start = match (home, this.fallback.clone()) {
                    (Ok(home), _) => {
                        this.home = Some(home.clone());
                        home
                    }
                    (Err(error), Some(fallback)) => {
                        this.error = Some(format!("No se pudo leer el home: {error}"));
                        fallback
                    }
                    (Err(error), None) => {
                        this.listing = Listing::Unavailable(error);
                        cx.notify();
                        return;
                    }
                };
                this.started = true;
                // Respeta lo que se haya escrito mientras tanto.
                if this.input.read(cx).value().trim().is_empty() {
                    this.navigate(&start, window, cx);
                } else {
                    this.refresh(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// «Reintentar» tras un arranque fallido: la fuente vuelve a conectar.
    pub(crate) fn retry(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.start(window, cx);
    }

    /// Reinterpreta el campo: lista la carpeta si cambió y vuelve a filtrar.
    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        if !self.is_ready() {
            return;
        }
        let value = self.input.read(cx).value().to_string();
        self.query = path::parse(&value, self.home.as_deref());
        self.error = None;
        if self.listing.dir() != Some(self.query.dir.as_str()) {
            self.load(self.query.dir.clone(), cx);
        }
        self.refilter(cx);
    }

    /// Muestra `dir`, desde la caché o leyéndola en segundo plano.
    fn load(&mut self, dir: String, cx: &mut Context<'_, Self>) {
        if let Some(cached) = self.cache.get(&dir) {
            self.listing = match cached.clone() {
                Ok(entries) => Listing::Ready(dir, entries),
                Err(error) => Listing::Failed(dir, error),
            };
            return;
        }
        self.listing = Listing::Loading(dir.clone());
        let generation = self.generation;
        let source = self.source.clone();
        cx.spawn(async move |this, cx| {
            let target = dir.clone();
            let result = cx
                .background_executor()
                .spawn(async move { source.list(&target) })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.cache.insert(dir.clone(), result.clone());
                // Solo se pinta si sigue siendo la carpeta escrita.
                if this.query.dir == dir {
                    this.listing = match result {
                        Ok(entries) => Listing::Ready(dir, entries),
                        Err(error) => Listing::Failed(dir, error),
                    };
                    this.refilter(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn refilter(&mut self, cx: &mut Context<'_, Self>) {
        self.matches = path::filter(self.listing.entries(), &self.query.filter);
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// Pone `dir` en el campo y lo lista.
    fn navigate(&mut self, dir: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let value = path::field_value(dir);
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
        self.refresh(cx);
    }

    fn step(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.matches.is_empty() {
            return;
        }
        let len = self.matches.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn selected_dir(&self) -> Option<String> {
        let found = self.matches.get(self.selected)?;
        let name = self.listing.entries().get(found.index)?;
        Some(path::join(&self.query.dir, name))
    }

    /// Entra en la subcarpeta elegida.
    fn descend(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(dir) = self.selected_dir() {
            self.navigate(&dir, window, cx);
        }
    }

    /// Borra el filtro o, si no hay, sube a la carpeta padre.
    fn ascend(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = if self.query.filter.is_empty() {
            path::parent(&self.query.dir)
        } else {
            self.query.dir.clone()
        };
        self.navigate(&target, window, cx);
    }

    fn enter(&mut self, secondary: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !secondary && !self.query.filter.is_empty() && !self.matches.is_empty() {
            self.descend(window, cx);
        } else {
            self.submit(cx);
        }
    }

    /// Valida la ruta escrita y, si es una carpeta, la emite.
    pub(crate) fn submit(&mut self, cx: &mut Context<'_, Self>) {
        if self.submitting || !self.is_ready() {
            return;
        }
        let target = self.query.target();
        self.submitting = true;
        self.error = None;
        let generation = self.generation;
        let source = self.source.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { source.probe(&target) })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.submitting = false;
                match result {
                    Ok(root) => cx.emit(FolderBrowserEvent::Submit(root)),
                    Err(error) => {
                        this.error = Some(capitalize(&error));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
