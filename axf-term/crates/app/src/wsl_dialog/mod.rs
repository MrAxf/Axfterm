//! Diálogo «Añadir proyecto WSL»: elige la distro (de los perfiles WSL de la
//! config) y navega por sus carpetas con el teclado.
//!
//! El campo contiene una ruta: la carpeta hasta la última `/` se lista y el
//! resto filtra sus subcarpetas. ↑/↓ eligen, Tab (o Enter con filtro) entra
//! en la carpeta elegida, Alt+↑ sube y Enter sin filtro añade la carpeta
//! actual; Ctrl+Enter añade exactamente lo escrito. Las lecturas de WSL corren
//! en el executor de fondo y la ruta se valida antes de añadirla.

mod fs;
mod path;
mod render;

use std::collections::HashMap;

use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy,
    UniformListScrollHandle, Window,
};

use path::{Match, Query};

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

/// Contenido de la carpeta que se está mostrando.
#[derive(Clone, Debug)]
enum Listing {
    /// Aún sin carpeta (resolviendo el home de la distro).
    Idle,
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
            Self::Idle => None,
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

/// Vista del diálogo.
pub(crate) struct WslDialog {
    distros: Vec<String>,
    distro: usize,
    input: Entity<InputState>,
    /// Home de la distro elegida, cuando ya se conoce.
    home: Option<String>,
    query: Query,
    listing: Listing,
    /// Lecturas ya hechas en esta distro, por carpeta.
    cache: HashMap<String, Result<Vec<String>, String>>,
    matches: Vec<Match>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// Invalida respuestas de fondo de una distro anterior.
    generation: u64,
    /// Validando la ruta antes de añadirla.
    submitting: bool,
    error: Option<String>,
    focus: FocusHandle,
}

impl std::fmt::Debug for WslDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WslDialog")
            .field("distros", &self.distros)
            .field("query", &self.query)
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
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("~/proyecto"));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.refresh(cx),
            InputEvent::PressEnter { secondary, .. } => this.enter(*secondary, window, cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let mut dialog = Self {
            distros,
            distro: 0,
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
            error: None,
            focus: cx.focus_handle(),
        };
        if !dialog.distros.is_empty() {
            dialog.select_distro(0, window, cx);
        }
        dialog
    }

    fn distro_name(&self) -> Option<String> {
        self.distros.get(self.distro).cloned()
    }

    /// Cambia de distro: olvida lo leído y empieza en su home.
    fn select_distro(&mut self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(distro) = self.distros.get(index).cloned() else {
            return;
        };
        self.distro = index;
        self.generation = self.generation.wrapping_add(1);
        self.home = None;
        self.cache.clear();
        self.listing = Listing::Idle;
        self.matches.clear();
        self.error = None;
        self.submitting = false;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let generation = self.generation;
        cx.spawn_in(window, async move |this, cx| {
            let home = cx
                .background_executor()
                .spawn(async move { fs::home_directory(&distro) })
                .await;
            this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                let start = match home {
                    Ok(home) => {
                        this.home = Some(home.clone());
                        home
                    }
                    Err(error) => {
                        this.error = Some(format!("No se pudo leer el home: {error}"));
                        "/".to_owned()
                    }
                };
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

    /// Reinterpreta el campo: lista la carpeta si cambió y vuelve a filtrar.
    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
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
        let Some(distro) = self.distro_name() else {
            return;
        };
        self.listing = Listing::Loading(dir.clone());
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let target = dir.clone();
            let result = cx
                .background_executor()
                .spawn(async move { fs::list_directories(&distro, &target) })
                .await
                .map_err(|error| error.to_string());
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

    /// Valida la ruta escrita en la distro y, si es una carpeta, la añade.
    fn submit(&mut self, cx: &mut Context<'_, Self>) {
        if self.submitting {
            return;
        }
        let Some(distro) = self.distro_name() else {
            return;
        };
        let target = self.query.target();
        self.submitting = true;
        self.error = None;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let probe_distro = distro.clone();
            let result = cx
                .background_executor()
                .spawn(async move { fs::probe_directory(&probe_distro, &target) })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.submitting = false;
                match result {
                    Ok(root) => cx.emit(WslDialogEvent::Submit { distro, root }),
                    Err(error) => {
                        this.error = Some(capitalize(&error.to_string()));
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
