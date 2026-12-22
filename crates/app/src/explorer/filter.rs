//! Filtro por nombre y modo «Cambios»: estrechan el árbol a una lista de
//! rutas, con sus carpetas padre y todo desplegado.
//!
//! El filtro busca en todo el proyecto (no solo en lo desplegado) en segundo
//! plano y con una pequeña espera mientras se escribe; los resultados
//! anteriores se mantienen hasta tener los nuevos. «Cambios» usa las
//! decoraciones git ya leídas y no toca el disco; con texto en el filtro,
//! se cruza con él.

use std::time::Duration;

use axf_files::{SearchHit, name_matches, name_of, normalize_query};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, Subscription, Task, Window,
};

use super::ExplorerView;
use super::tree::{Row, virtual_rows};

/// Espera tras la última tecla antes de buscar.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(140);

/// Estado del filtro.
#[derive(Default)]
pub(super) struct Filter {
    /// Campo de texto (se crea al primer pintado: necesita la ventana).
    pub(super) input: Option<Entity<InputState>>,
    /// Consulta normalizada; vacía si no hay filtro.
    pub(super) query: String,
    /// Coincidencias de la última búsqueda terminada.
    pub(super) hits: Vec<SearchHit>,
    /// Búsqueda en curso.
    pub(super) searching: bool,
    /// La última búsqueda se cortó en el tope.
    pub(super) truncated: bool,
    /// La última búsqueda falló.
    pub(super) failed: Option<String>,
    /// Solo lo que git marca como cambiado.
    pub(super) changes_only: bool,
    generation: u64,
    task: Option<Task<()>>,
    _subscription: Option<Subscription>,
}

impl ExplorerView {
    /// Crea el campo del filtro si aún no existe.
    pub(super) fn ensure_filter_input(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.filter.input.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filtrar archivos…"));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.on_filter_input(cx),
                InputEvent::PressEnter { .. } => this.leave_filter(window, cx),
                _ => {}
            });
        self.filter.input = Some(input);
        self.filter._subscription = Some(subscription);
    }

    /// ¿Hay filtro o «Cambios» activos?
    pub(super) fn narrowing(&self) -> bool {
        !self.filter.query.is_empty() || self.filter.changes_only
    }

    /// Filas visibles según el modo.
    pub(super) fn visible_rows(&self, cx: &App) -> Vec<Row> {
        if self.filter.changes_only {
            let Some(decorations) = self
                .project
                .and_then(|project| self.model.read(cx).git_decorations(project))
            else {
                return Vec::new();
            };
            let query = &self.filter.query;
            return virtual_rows(
                decorations
                    .changed()
                    .filter(|(path, ..)| query.is_empty() || name_matches(name_of(path), query))
                    .map(|(path, _, dir)| (path, dir)),
            );
        }
        if !self.filter.query.is_empty() {
            return virtual_rows(
                self.filter
                    .hits
                    .iter()
                    .map(|hit| (hit.rel.as_str(), hit.kind == axf_files::EntryKind::Dir)),
            );
        }
        self.tree.rows()
    }

    /// El texto del campo cambió: programa la búsqueda.
    fn on_filter_input(&mut self, cx: &mut Context<'_, Self>) {
        let Some(input) = self.filter.input.as_ref() else {
            return;
        };
        let query = normalize_query(&input.read(cx).value()).unwrap_or_default();
        if query == self.filter.query {
            return;
        }
        self.filter.query = query;
        self.filter.generation = self.filter.generation.wrapping_add(1);
        self.filter.failed = None;
        if self.filter.query.is_empty() || self.filter.changes_only {
            // «Cambios» filtra en memoria; sin texto no hay nada que buscar.
            self.filter.task = None;
            self.filter.searching = false;
            self.filter.hits.clear();
            self.filter.truncated = false;
            cx.notify();
            return;
        }
        self.search(cx);
    }

    /// Busca la consulta actual en segundo plano.
    fn search(&mut self, cx: &mut Context<'_, Self>) {
        let Some(location) = self.location.clone() else {
            return;
        };
        let query = self.filter.query.clone();
        let options = self.options.clone();
        let generation = self.filter.generation;
        self.filter.searching = true;
        self.filter.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            let result = cx
                .background_executor()
                .spawn(async move { location.search(&query, &options) })
                .await;
            this.update(cx, |this, cx| {
                if this.filter.generation != generation {
                    return;
                }
                this.filter.searching = false;
                match result {
                    Ok(result) => {
                        this.filter.hits = result.hits;
                        this.filter.truncated = result.truncated;
                        this.filter.failed = None;
                    }
                    Err(error) => {
                        this.filter.hits.clear();
                        this.filter.truncated = false;
                        this.filter.failed = Some(error.to_string());
                    }
                }
                this.cursor = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Enfoca el campo del filtro; con `text`, lo añade a lo que hubiera
    /// (escribir con el árbol enfocado empieza a filtrar).
    pub(super) fn open_filter(
        &mut self,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.ensure_filter_input(window, cx);
        let Some(input) = self.filter.input.clone() else {
            return;
        };
        if let Some(text) = text {
            input.update(cx, |state, cx| {
                let value = format!("{}{text}", state.value());
                state.set_value(value, window, cx);
            });
            // `set_value` no emite `Change`: se aplica aquí.
            self.on_filter_input(cx);
        }
        window.focus(&input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Del campo al árbol, con el cursor en la primera fila si no tenía.
    pub(super) fn leave_filter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_tree(window, cx);
    }

    /// Quita el filtro y «Cambios».
    pub(super) fn clear_filter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(input) = self.filter.input.clone() {
            input.update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.reset_filter();
        cx.notify();
    }

    /// Olvida consulta, resultados y «Cambios» (cambio de proyecto).
    pub(super) fn reset_filter(&mut self) {
        self.filter.query.clear();
        self.filter.hits.clear();
        self.filter.searching = false;
        self.filter.truncated = false;
        self.filter.failed = None;
        self.filter.changes_only = false;
        self.filter.generation = self.filter.generation.wrapping_add(1);
        self.filter.task = None;
    }

    /// Activa o quita «Cambios».
    pub(super) fn toggle_changes(&mut self, cx: &mut Context<'_, Self>) {
        self.filter.changes_only = !self.filter.changes_only;
        self.cursor = None;
        if !self.filter.changes_only && !self.filter.query.is_empty() {
            // Al salir de «Cambios» con texto, toca buscar en disco.
            self.filter.generation = self.filter.generation.wrapping_add(1);
            self.search(cx);
        }
        cx.notify();
    }

    /// Con el filtro activo, lleva al árbol normal desplegado hasta `rel`
    /// (y lo despliega si es una carpeta).
    pub(super) fn reveal_from_filter(
        &mut self,
        rel: &str,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        self.clear_filter(window, cx);
        self.reveal_path(project, rel, is_dir, cx);
        window.focus(&self.focus, cx);
    }
}

#[cfg(feature = "studio")]
impl ExplorerView {
    /// Studio: escribe `text` en el filtro.
    pub(crate) fn studio_filter(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_filter(Some(text), window, cx);
    }

    /// Studio: activa «Cambios» con el árbol enfocado.
    pub(crate) fn studio_changes(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.filter.changes_only {
            self.toggle_changes(cx);
        }
        self.focus_tree(window, cx);
    }
}
