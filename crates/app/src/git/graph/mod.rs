//! Grafo de commits de la sección Git, en su propia vista.
//!
//! Lee `git log` en segundo plano cuando cambia el estado del repo (la
//! revisión del modelo) y la sección está a la vista y desplegada; coloca
//! los commits en carriles (`axf_git::graph`) y pinta una fila por commit.
//! Cada commit se despliega para ver sus archivos y abrir su diff.
//!
//! - `rows`: filas (commits, archivos, carga) y fecha relativa.
//! - `render`: celdas del grafo, refs, filas y estados vacíos.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `card`: tarjeta de un commit al pasar el ratón.

mod card;
mod menu;
mod render;
mod rows;

use std::collections::{HashMap, HashSet};

use axf_git::cli::QUERY_TIMEOUT;
use axf_git::log::{self, LogScope, PAGE};
use axf_git::{
    Commit, CommitDetails, CommitFile, GitError, GraphRow, WebRemote, graph, ops, remote_web,
};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, ScrollStrategy,
    Subscription, Task, UniformListScrollHandle, Window,
};
use axf_workspace::ProjectId;

use crate::model::AppModel;
use rows::Item;

/// Máximo de commits con archivos en memoria.
const MAX_CACHED_FILES: usize = 256;

/// Eventos hacia la sección Git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitGraphEvent {
    /// Esc: soltar el foco (volver a la terminal).
    Dismiss,
}

/// Acción sobre una fila del grafo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GraphAction {
    /// Desplegar o plegar un commit.
    Toggle,
    /// `git show` del commit entero en una pestaña.
    ShowCommit,
    /// Diff de un archivo del commit en una pestaña.
    OpenDiff,
    /// Abrir el archivo (tal como está ahora) en el editor.
    OpenFile,
    CopyHash,
    CopyMessage,
    CopyPath,
    /// Abrir el commit en la web del remoto (GitHub…).
    OpenWeb,
}

/// Menú abierto con el teclado.
struct KeyboardMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

/// Vista del grafo.
pub(crate) struct GitGraphView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    project: Option<ProjectId>,
    /// A la vista y desplegada: solo entonces se lee el historial.
    active: bool,
    /// Revisión del estado de la que es el historial leído.
    revision: Option<u64>,
    /// Alcance con el que se leyó.
    all: bool,
    limit: usize,
    commits: Vec<Commit>,
    layout: Vec<GraphRow>,
    /// Hay más historial que el leído.
    more: bool,
    loading: bool,
    error: Option<GitError>,
    load_task: Option<Task<()>>,
    expanded: HashSet<String>,
    files: HashMap<String, Vec<CommitFile>>,
    files_tasks: HashMap<String, Task<()>>,
    /// Fecha, mensaje y estadística de los commits por los que se pasó.
    details: HashMap<String, CommitDetails>,
    details_tasks: HashMap<String, Task<()>>,
    /// Página web del remoto (para «Abrir en GitHub»).
    web: Option<WebRemote>,
    /// Tarjeta del commit bajo el ratón, a la izquierda del panel.
    card: Option<card::HoverCard>,
    /// El ratón está dentro de la tarjeta: no se oculta.
    card_hovered: bool,
    /// Fila de commit bajo el ratón.
    hovered_row: Option<usize>,
    /// Mostrar u ocultar la tarjeta tras una breve espera.
    card_task: Option<Task<()>>,
    rows: Vec<Item>,
    /// Clave de la fila seleccionada (`Item::key`).
    cursor: Option<String>,
    menu: Option<KeyboardMenu>,
}

impl std::fmt::Debug for GitGraphView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitGraphView")
            .field("project", &self.project)
            .field("commits", &self.commits.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<GitGraphEvent> for GitGraphView {}

impl Focusable for GitGraphView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl GitGraphView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            model,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            project: None,
            active: false,
            revision: None,
            all: false,
            limit: PAGE,
            commits: Vec::new(),
            layout: Vec::new(),
            more: false,
            loading: false,
            error: None,
            load_task: None,
            expanded: HashSet::new(),
            files: HashMap::new(),
            files_tasks: HashMap::new(),
            details: HashMap::new(),
            details_tasks: HashMap::new(),
            web: None,
            card: None,
            card_hovered: false,
            hovered_row: None,
            card_task: None,
            rows: Vec::new(),
            cursor: None,
            menu: None,
        }
    }

    /// Lo llama la sección Git al sincronizarse con el modelo: proyecto,
    /// visibilidad y, si cambió el repo o el alcance, relectura.
    pub(crate) fn set_context(
        &mut self,
        project: Option<ProjectId>,
        active: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if project != self.project {
            self.project = project;
            self.revision = None;
            self.limit = PAGE;
            self.commits.clear();
            self.layout.clear();
            self.more = false;
            self.error = None;
            self.load_task = None;
            self.loading = false;
            self.expanded.clear();
            self.files.clear();
            self.files_tasks.clear();
            self.details.clear();
            self.details_tasks.clear();
            self.web = None;
            self.card = None;
            self.card_task = None;
            self.cursor = None;
            self.menu = None;
            self.rebuild();
            cx.notify();
        }
        self.active = active;
        let (revision, all) = {
            let model = self.model.read(cx);
            let revision = project
                .and_then(|id| model.git(id))
                .map(|state| state.revision);
            (revision, model.git_graph_all())
        };
        if all != self.all {
            self.all = all;
            self.revision = None;
            self.limit = PAGE;
        }
        if active && revision.is_some() && revision != self.revision {
            self.revision = revision;
            self.reload(cx);
        }
    }

    /// Enfoca el grafo para navegar con el teclado.
    pub(crate) fn focus_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.cursor.is_none() {
            self.cursor = self.rows.first().map(|row| row.key(&self.commits));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Relee el historial ya.
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.reload(cx);
    }

    /// Alterna entre «Automático» (rama actual y su upstream) y todas.
    pub(crate) fn toggle_scope(&mut self, cx: &mut Context<'_, Self>) {
        let all = !self.all;
        self.model
            .update(cx, |model, cx| model.set_git_graph_all(all, cx));
    }

    /// Alcance actual.
    pub(crate) fn shows_all(&self) -> bool {
        self.all
    }

    /// Lee el historial en segundo plano.
    fn reload(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let (repo, upstream, has_commits) = {
            let model = self.model.read(cx);
            let Some(state) = model.git(project) else {
                return;
            };
            let branch = state.status.as_ref().map(|status| &status.branch);
            (
                state.repo().clone(),
                branch.and_then(|branch| branch.upstream.clone()),
                branch.is_some_and(|branch| branch.oid.is_some()),
            )
        };
        // Repo sin commits: `git log HEAD` fallaría.
        if !has_commits {
            self.commits.clear();
            self.layout.clear();
            self.more = false;
            self.error = None;
            self.loading = false;
            // Una lectura anterior en curso traería el historial viejo.
            self.load_task = None;
            self.rebuild();
            self.hide_orphan_card(cx);
            cx.notify();
            return;
        }
        let scope = if self.all {
            LogScope::All
        } else {
            LogScope::Auto
        };
        let limit = self.limit;
        self.loading = true;
        cx.notify();
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let commits =
                        log::read(&repo, &scope, upstream.as_deref(), limit, QUERY_TIMEOUT)?;
                    let layout = graph::layout(&commits);
                    // Sin remoto web no hay enlace, pero el grafo sigue.
                    let web = remote_web::read(&repo, upstream.as_deref())
                        .inspect_err(|error| tracing::debug!("sin remoto web: {error}"))
                        .ok()
                        .flatten();
                    Ok::<_, GitError>((commits, layout, web))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != Some(project) {
                    return;
                }
                this.loading = false;
                match result {
                    Ok((commits, layout, web)) => {
                        this.web = web;
                        this.more = commits.len() >= limit;
                        this.commits = commits;
                        this.layout = layout;
                        this.error = None;
                        let ids: HashSet<&str> = this
                            .commits
                            .iter()
                            .map(|commit| commit.id.as_str())
                            .collect();
                        this.expanded.retain(|id| ids.contains(id.as_str()));
                        if this.files.len() > MAX_CACHED_FILES {
                            this.files.retain(|id, _| ids.contains(id.as_str()));
                        }
                        if this.details.len() > MAX_CACHED_FILES {
                            this.details.retain(|id, _| ids.contains(id.as_str()));
                        }
                    }
                    Err(error) => {
                        tracing::debug!("no se pudo leer el historial: {error}");
                        this.error = Some(error);
                    }
                }
                this.rebuild();
                this.hide_orphan_card(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Pide otra página de historial.
    fn load_more(&mut self, cx: &mut Context<'_, Self>) {
        if self.more && !self.loading {
            self.limit += PAGE;
            self.reload(cx);
        }
    }

    /// Recalcula las filas (y suelta el cursor si su fila ya no está).
    fn rebuild(&mut self) {
        self.rows = rows::build(&self.commits, &self.expanded, &self.files, self.more);
        if let Some(cursor) = &self.cursor
            && !self
                .rows
                .iter()
                .any(|row| &row.key(&self.commits) == cursor)
        {
            self.cursor = None;
        }
    }

    /// Despliega o pliega un commit; la primera vez lee sus archivos.
    fn set_expanded(&mut self, index: usize, expanded: bool, cx: &mut Context<'_, Self>) {
        let Some(commit) = self.commits.get(index).cloned() else {
            return;
        };
        let changed = if expanded {
            self.expanded.insert(commit.id.clone())
        } else {
            self.expanded.remove(&commit.id)
        };
        if !changed {
            return;
        }
        if expanded && !self.files.contains_key(&commit.id) {
            self.read_files(commit, cx);
        }
        self.rebuild();
        cx.notify();
    }

    /// El commit de `row` enseña sus archivos.
    fn is_expanded(&self, row: Item) -> bool {
        row.commit()
            .and_then(|index| self.commits.get(index))
            .is_some_and(|commit| self.expanded.contains(&commit.id))
    }

    fn toggle_commit(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let expanded = self.is_expanded(Item::Commit(index));
        self.set_expanded(index, !expanded, cx);
    }

    /// Lee en segundo plano los archivos de `commit`.
    fn read_files(&mut self, commit: Commit, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        if self.files_tasks.contains_key(&commit.id) {
            return;
        }
        let Some(repo) = self
            .model
            .read(cx)
            .git(project)
            .map(|state| state.repo().clone())
        else {
            return;
        };
        let id = commit.id.clone();
        let task = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { log::read_commit_files(&repo, &commit, QUERY_TIMEOUT) })
                    .await;
                this.update(cx, |this, cx| {
                    if this.project != Some(project) {
                        return;
                    }
                    this.files_tasks.remove(&id);
                    match result {
                        Ok(files) => {
                            this.files.insert(id, files);
                        }
                        Err(error) => {
                            tracing::debug!("no se pudieron leer los archivos del commit: {error}");
                            // Sin archivos: se pliega para poder reintentarlo.
                            this.expanded.remove(&id);
                        }
                    }
                    this.rebuild();
                    cx.notify();
                })
                .ok();
            }
        });
        self.files_tasks.insert(id, task);
    }

    /// Lee en segundo plano fecha, mensaje y estadística de un commit (la
    /// primera vez que se pasa el ratón por él).
    fn request_details(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let Some(id) = self.commits.get(index).map(|commit| commit.id.clone()) else {
            return;
        };
        if self.details.contains_key(&id) || self.details_tasks.contains_key(&id) {
            return;
        }
        let Some(repo) = self
            .model
            .read(cx)
            .git(project)
            .map(|state| state.repo().clone())
        else {
            return;
        };
        let task = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                let read = id.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { log::read_details(&repo, &read, QUERY_TIMEOUT) })
                    .await;
                this.update(cx, |this, cx| {
                    if this.project != Some(project) {
                        return;
                    }
                    this.details_tasks.remove(&id);
                    match result {
                        Ok(details) => {
                            this.details.insert(id, details);
                        }
                        Err(error) => tracing::debug!("sin detalles del commit: {error}"),
                    }
                    cx.notify();
                })
                .ok();
            }
        });
        self.details_tasks.insert(id, task);
    }

    fn select(&mut self, key: String, cx: &mut Context<'_, Self>) {
        self.cursor = Some(key);
        cx.notify();
    }

    fn cursor_row(&self) -> Option<(usize, Item)> {
        let cursor = self.cursor.as_deref()?;
        self.rows
            .iter()
            .position(|row| row.key(&self.commits) == cursor)
            .map(|index| (index, self.rows[index]))
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        let current = self.cursor_row().map(|(index, _)| index);
        let next = match (current, delta) {
            (_, isize::MIN) => 0,
            (_, isize::MAX) => last,
            (Some(index), delta) => (index as isize + delta).clamp(0, last as isize) as usize,
            (None, _) => 0,
        };
        self.cursor = Some(self.rows[next].key(&self.commits));
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        cx.notify();
    }

    /// ←: pliega el commit o sube desde un archivo a su commit.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        match self.cursor_row() {
            Some((_, Item::Commit(index))) => self.set_expanded(index, false, cx),
            Some((_, Item::File { commit, .. } | Item::Loading(commit))) => {
                let key = Item::Commit(commit).key(&self.commits);
                self.select(key, cx);
            }
            Some((_, Item::LoadMore)) | None => {}
        }
    }

    /// →: despliega el commit o baja a su primer archivo.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((_, row @ Item::Commit(index))) = self.cursor_row() {
            if self.is_expanded(row) {
                self.move_cursor(1, cx);
            } else {
                self.set_expanded(index, true, cx);
            }
        }
    }

    /// Enter: despliega el commit, abre el diff del archivo o carga más.
    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.cursor_row() {
            Some((_, Item::Commit(index))) => self.toggle_commit(index, cx),
            Some((_, row @ Item::File { .. })) => self.run(row, GraphAction::OpenDiff, window, cx),
            Some((_, Item::LoadMore)) => self.load_more(cx),
            Some((_, Item::Loading(_))) | None => {}
        }
    }

    fn run_on_cursor(
        &mut self,
        action: GraphAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some((_, row)) = self.cursor_row() {
            self.run(row, action, window, cx);
        }
    }

    /// Ejecuta `action` sobre `row`.
    fn run(
        &mut self,
        row: Item,
        action: GraphAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        let Some(commit) = row
            .commit()
            .and_then(|index| self.commits.get(index))
            .cloned()
        else {
            if row == Item::LoadMore {
                self.load_more(cx);
            }
            return;
        };
        let file = match row {
            Item::File { file, .. } => self
                .files
                .get(&commit.id)
                .and_then(|files| files.get(file))
                .cloned(),
            _ => None,
        };
        match action {
            GraphAction::Toggle => {
                if let Some(index) = row.commit() {
                    self.toggle_commit(index, cx);
                }
            }
            GraphAction::ShowCommit | GraphAction::OpenDiff => {
                let pager = self.model.read(cx).config.git.pager.clone();
                let (title, args) = match (&file, action) {
                    (Some(file), GraphAction::OpenDiff) => (
                        format!("{} · {}", commit.short(), file.name()),
                        ops::show_args(
                            &commit.id,
                            Some((&file.path, file.orig_path.as_deref())),
                            &pager,
                        ),
                    ),
                    _ => (
                        format!("show · {}", commit.short()),
                        ops::show_args(&commit.id, None, &pager),
                    ),
                };
                self.model.update(cx, |model, cx| {
                    model.run_git_command(project, title, &args, window, cx);
                });
            }
            GraphAction::OpenFile => {
                let Some(file) = file else {
                    return;
                };
                let rel = self
                    .model
                    .read(cx)
                    .git(project)
                    .and_then(|state| state.info.clone())
                    .and_then(|info| info.project_rel(&file.path).map(str::to_owned));
                self.model.update(cx, |model, cx| match rel {
                    Some(rel) => model.open_file(project, &rel, window, cx),
                    None => model.notify_info(
                        "El archivo está fuera de la carpeta del proyecto",
                        None,
                        None,
                        cx,
                    ),
                });
            }
            GraphAction::CopyHash => {
                self.model
                    .update(cx, |model, cx| model.copy_text(commit.id.clone(), cx));
            }
            GraphAction::CopyMessage => {
                self.model
                    .update(cx, |model, cx| model.copy_text(commit.subject.clone(), cx));
            }
            GraphAction::OpenWeb => {
                if let Some(web) = &self.web {
                    cx.open_url(&web.commit_url(&commit.id));
                }
            }
            GraphAction::CopyPath => {
                if let Some(file) = file {
                    self.model
                        .update(cx, |model, cx| model.copy_text(file.path.clone(), cx));
                }
            }
        }
    }

    /// Esc: suelta el foco.
    fn escape(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(GitGraphEvent::Dismiss);
    }
}
