//! Explorador de archivos del proyecto actual (vista del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, lee cada carpeta al desplegarla
//! (en segundo plano: disco local o `wsl.exe`), vigila los proyectos locales
//! y recuerda en la sesión las carpetas desplegadas. Los archivos se
//! arrastran a la terminal como si vinieran del Explorador de Windows y se
//! abren con las reglas de `[files]`.
//!
//! - `tree`: modelo puro de carpetas y filas visibles.
//! - `filter`: filtro por nombre en todo el proyecto y modo «Cambios».
//! - `file_icons`: icono por nombre o extensión.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `render`: cabecera, filtro, filas, estados vacíos y pie.
//! - `row`: una fila del árbol (guías, git, acciones al pasar el ratón).

pub(crate) mod file_icons;
mod filter;
mod menu;
mod render;
mod row;
pub(crate) mod tree;

use std::collections::BTreeSet;

use axf_files::{DirChanges, ListOptions, ProjectLocation, parent_rel};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, ScrollStrategy,
    Subscription, Task, UniformListScrollHandle, Window,
};
use axf_workspace::ProjectId;

use crate::model::AppModel;
use filter::Filter;
use tree::{DirState, Row, RowKind, Tree};

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExplorerEvent {
    /// El explorador suelta el foco (Esc): volver a la terminal.
    Dismiss,
}

/// Menú abierto con el teclado.
struct KeyboardMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

/// Vista del explorador.
pub(crate) struct ExplorerView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// Proyecto mostrado (el actual, o el último si no hay pestaña enfocada).
    project: Option<ProjectId>,
    location: Option<ProjectLocation>,
    options: ListOptions,
    tree: Tree,
    /// Filas visibles del último pintado.
    rows: Vec<Row>,
    /// Fila seleccionada (ruta relativa).
    cursor: Option<String>,
    /// Invalida las lecturas en curso al cambiar de proyecto u opciones.
    generation: u64,
    /// Fila que hay que hacer visible cuando se cargue.
    pending_reveal: Option<String>,
    watcher: Option<Task<()>>,
    menu: Option<KeyboardMenu>,
    /// Revisión del estado git y decoraciones activas del último pintado:
    /// si cambian, se repinta.
    git_mark: Option<(u64, bool)>,
    /// Filtro por nombre y «Cambios».
    filter: Filter,
}

impl std::fmt::Debug for ExplorerView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExplorerView")
            .field("project", &self.project)
            .field("cursor", &self.cursor)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ExplorerEvent> for ExplorerView {}

impl Focusable for ExplorerView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ExplorerView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |this, _, cx| this.sync(cx)).detach();
        let mut view = Self {
            model,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            project: None,
            location: None,
            options: ListOptions::default(),
            tree: Tree::default(),
            rows: Vec::new(),
            cursor: None,
            generation: 0,
            pending_reveal: None,
            watcher: None,
            menu: None,
            git_mark: None,
            filter: Filter::default(),
        };
        view.sync(cx);
        view
    }

    /// Enfoca el árbol para navegar con el teclado.
    pub(crate) fn focus_tree(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.cursor_row(cx).is_none() {
            self.cursor = self
                .visible_rows(cx)
                .into_iter()
                .find(Row::is_entry)
                .map(|row| row.rel);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Vuelve a leer todas las carpetas cargadas.
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        for dir in self.tree.loaded_dirs() {
            self.load(&dir, true, cx);
        }
    }

    /// Despliega hasta la carpeta `rel` (la de una terminal), la despliega
    /// también y la selecciona.
    pub(crate) fn reveal(&mut self, project: ProjectId, rel: &str, cx: &mut Context<'_, Self>) {
        self.reveal_path(project, rel, true, cx);
    }

    /// Despliega hasta `rel` y lo selecciona; `expand` despliega también
    /// `rel` (solo para carpetas).
    fn reveal_path(
        &mut self,
        project: ProjectId,
        rel: &str,
        expand: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if self.project != Some(project) {
            return;
        }
        if self.narrowing() {
            // La terminal pide el árbol normal.
            self.reset_filter();
        }
        for dir in self.tree.reveal(rel) {
            self.load(&dir, false, cx);
        }
        if expand && !rel.is_empty() {
            self.tree.set_expanded(rel, true);
            self.load(rel, false, cx);
        }
        self.persist_expanded(cx);
        self.cursor = (!rel.is_empty()).then(|| rel.to_owned());
        self.pending_reveal = self.cursor.clone();
        cx.notify();
    }

    /// Sigue al proyecto actual y a `[files]`.
    fn sync(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let alive = |id: ProjectId| model.workspace.project(id).is_some();
        let project = model
            .workspace
            .current_project()
            .or(self.project.filter(|id| alive(*id)))
            .or_else(|| model.workspace.projects().first().map(|project| project.id));
        let location = project.and_then(|id| model.project_location(id));
        let options = model.list_options();
        let git_mark = project
            .and_then(|id| model.git(id))
            .map(|git| (git.revision, model.config.git.explorer_decorations));
        let repaint = git_mark != self.git_mark;
        self.git_mark = git_mark;
        if project != self.project || location != self.location {
            let expanded = project
                .and_then(|id| model.workspace.dock().expanded_dirs(id).cloned())
                .unwrap_or_default();
            self.switch_project(project, location, options, expanded, cx);
        } else if options != self.options {
            self.options = options;
            self.reload_all(cx);
        }
        if repaint {
            cx.notify();
        }
    }

    fn switch_project(
        &mut self,
        project: Option<ProjectId>,
        location: Option<ProjectLocation>,
        options: ListOptions,
        expanded: BTreeSet<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.project = project;
        self.location = location;
        self.options = options;
        self.cursor = None;
        self.menu = None;
        self.reset_filter();
        self.tree = Tree::with_expanded(expanded);
        self.start_watch(cx);
        self.reload_all(cx);
    }

    /// Olvida lo leído y vuelve a leer la raíz y lo desplegado.
    fn reload_all(&mut self, cx: &mut Context<'_, Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.tree = Tree::with_expanded(self.tree.expanded().clone());
        if self.location.is_none() {
            cx.notify();
            return;
        }
        let dirs: Vec<String> = std::iter::once(String::new())
            .chain(self.tree.expanded().iter().cloned())
            .collect();
        for dir in dirs {
            self.load(&dir, false, cx);
        }
        cx.notify();
    }

    /// Lee una carpeta en segundo plano. Sin `force` no relee lo ya leído;
    /// con `force` conserva el contenido anterior hasta tener el nuevo.
    fn load(&mut self, rel: &str, force: bool, cx: &mut Context<'_, Self>) {
        let Some(location) = self.location.clone() else {
            return;
        };
        if !self.tree.begin_load(rel) && !force {
            return;
        }
        let options = self.options.clone();
        let generation = self.generation;
        let dir = rel.to_owned();
        cx.spawn(async move |this, cx| {
            let target = dir.clone();
            let result = cx
                .background_executor()
                .spawn(async move { location.list(&target, &options) })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let state = match result {
                    Ok(entries) => DirState::Ready(entries),
                    Err(error) => DirState::Failed(error.to_string()),
                };
                this.tree.set_dir(dir, state);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Vigila el proyecto local y relee las carpetas que cambian.
    fn start_watch(&mut self, cx: &mut Context<'_, Self>) {
        self.watcher = None;
        let (Some(ProjectLocation::Local(root)), Some(project)) = (&self.location, self.project)
        else {
            return;
        };
        let root = root.clone();
        self.watcher = Some(cx.spawn(async move |this, cx| {
            let watched = root.clone();
            let watcher = cx
                .background_executor()
                .spawn(async move { axf_files::watch(&watched) })
                .await;
            let watcher = match watcher {
                Ok(watcher) => watcher,
                Err(error) => {
                    tracing::warn!("{error}");
                    return;
                }
            };
            while let Ok(changes) = watcher.changes.recv().await {
                let alive = this.update(cx, |this, cx| {
                    if this.project != Some(project) {
                        return false;
                    }
                    this.apply_changes(changes, cx);
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn apply_changes(&mut self, changes: DirChanges, cx: &mut Context<'_, Self>) {
        let loaded = self.tree.loaded_dirs();
        for dir in loaded {
            if changes.everything || changes.dirs.contains(&dir) {
                self.load(&dir, true, cx);
            }
        }
    }

    fn persist_expanded(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let dirs = self.tree.expanded().clone();
        self.model.update(cx, |model, cx| {
            model.set_explorer_expanded(project, dirs, cx)
        });
    }

    fn set_expanded(&mut self, rel: &str, expanded: bool, cx: &mut Context<'_, Self>) {
        // Con filtro el árbol es una lista fija: todo desplegado.
        if self.narrowing() {
            return;
        }
        if self.tree.set_expanded(rel, expanded) {
            if expanded {
                self.load(rel, false, cx);
            }
            self.persist_expanded(cx);
            cx.notify();
        }
    }

    fn toggle(&mut self, rel: &str, cx: &mut Context<'_, Self>) {
        let expanded = self.tree.is_expanded(rel);
        self.set_expanded(rel, !expanded, cx);
    }

    fn collapse_all(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.narrowing() {
            self.clear_filter(window, cx);
        }
        if self.tree.collapse_all() {
            self.cursor = None;
            self.persist_expanded(cx);
            cx.notify();
        }
    }

    fn select(&mut self, rel: &str, cx: &mut Context<'_, Self>) {
        self.cursor = Some(rel.to_owned());
        cx.notify();
    }

    /// Fila seleccionada (solo entradas reales).
    fn cursor_row(&self, cx: &App) -> Option<Row> {
        let cursor = self.cursor.as_deref()?;
        self.visible_rows(cx)
            .into_iter()
            .find(|row| row.is_entry() && row.rel == cursor)
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let rows: Vec<Row> = self
            .visible_rows(cx)
            .into_iter()
            .filter(Row::is_entry)
            .collect();
        if rows.is_empty() {
            return;
        }
        let current = self
            .cursor
            .as_deref()
            .and_then(|cursor| rows.iter().position(|row| row.rel == cursor));
        let next = match (current, delta) {
            (_, isize::MIN) => 0,
            (_, isize::MAX) => rows.len() - 1,
            (Some(index), delta) => {
                (index as isize + delta).clamp(0, rows.len() as isize - 1) as usize
            }
            (None, _) => 0,
        };
        self.cursor = Some(rows[next].rel.clone());
        self.pending_reveal = self.cursor.clone();
        cx.notify();
    }

    fn activate(&mut self, row: &Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        match row.kind {
            // Con filtro, una carpeta lleva al árbol normal desplegado ahí.
            RowKind::Dir { .. } if self.narrowing() => {
                let rel = row.rel.clone();
                self.reveal_from_filter(&rel, true, window, cx);
            }
            RowKind::Dir { .. } => self.toggle(&row.rel, cx),
            RowKind::File => {
                let Some(project) = self.project else {
                    return;
                };
                let rel = row.rel.clone();
                self.model
                    .update(cx, |model, cx| model.open_file(project, &rel, window, cx));
            }
            RowKind::Loading | RowKind::Error(_) => {}
        }
    }

    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(row) = self.cursor_row(cx) {
            self.activate(&row, window, cx);
        }
    }

    /// ←: pliega la carpeta o sube a la carpeta padre.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some(row) = self.cursor_row(cx) else {
            return;
        };
        if matches!(row.kind, RowKind::Dir { expanded: true }) && !self.narrowing() {
            self.set_expanded(&row.rel, false, cx);
        } else {
            let parent = parent_rel(&row.rel).to_owned();
            if !parent.is_empty() {
                self.select(&parent, cx);
            }
        }
    }

    /// →: despliega la carpeta o baja a su primer hijo.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some(row) = self.cursor_row(cx) else {
            return;
        };
        match row.kind {
            RowKind::Dir { expanded: false } if !self.narrowing() => {
                self.set_expanded(&row.rel, true, cx);
            }
            RowKind::Dir { expanded: true } => self.move_cursor(1, cx),
            _ => {}
        }
    }

    /// Esc: quita el filtro; sin filtro, devuelve el foco a la terminal.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.narrowing() {
            self.clear_filter(window, cx);
            self.focus_tree(window, cx);
        } else {
            cx.emit(ExplorerEvent::Dismiss);
        }
    }

    fn insert_cursor_path(&mut self, cx: &mut Context<'_, Self>) {
        let (Some(project), Some(rel)) = (self.project, self.cursor.clone()) else {
            return;
        };
        self.model
            .update(cx, |model, cx| model.insert_paths(project, &[rel], cx));
    }

    fn copy_cursor_path(&mut self, relative: bool, cx: &mut Context<'_, Self>) {
        let (Some(project), Some(rel)) = (self.project, self.cursor.clone()) else {
            return;
        };
        self.model
            .update(cx, |model, cx| model.copy_path(project, &rel, relative, cx));
    }

    /// Índice visible de la fila pendiente de revelar, y la consume.
    fn take_reveal_index(&mut self) -> Option<usize> {
        let target = self.pending_reveal.as_deref()?;
        let index = self
            .rows
            .iter()
            .position(|row| row.rel == target && row.is_entry())?;
        self.pending_reveal = None;
        Some(index)
    }

    fn scroll_to(&self, index: usize) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Center);
    }
}
