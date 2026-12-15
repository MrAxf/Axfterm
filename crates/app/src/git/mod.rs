//! Git del proyecto actual (sección del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, como el explorador. El estado
//! (rama y archivos) lo mantiene el modelo para todas las vistas; esta
//! sección añade las líneas `+/−` de cada archivo (`numstat`), que solo se
//! leen con la sección a la vista y cuando el estado cambia.
//!
//! - `rows`: filas (grupos plegables y archivos) y filtro por agente.
//! - `actions`: preparar, quitar, descartar, diff, commit, ramas y remotos.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `branch_picker`: selector de ramas (cambiar, seguir una remota, crear).
//! - `commit_wizard`: commit paso a paso según Conventional Commits.
//! - `graph`: grafo de commits (vista propia).
//! - `sections`: reparto del alto entre «Cambios» y «Grafo».
//! - `render`: cabecera, secciones, commit, confirmación, filas y estados
//!   vacíos.

mod actions;
mod branch_picker;
mod commit_wizard;
mod graph;
mod menu;
mod render;
mod rows;
mod sections;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use axf_git::cli::QUERY_TIMEOUT;
use axf_git::{GitError, Group, NumStat, Status, numstat};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels,
    Point, ScrollStrategy, Subscription, Task, UniformListScrollHandle, Window,
};
use axf_workspace::ProjectId;

use crate::model::{AppModel, GitLoad};
use crate::right_dock::DockPanel;
use branch_picker::{BranchPicker, BranchPickerEvent};
pub(crate) use commit_wizard::{CommitWizard, CommitWizardEvent};
use graph::{GitGraphEvent, GitGraphView};
use sections::Section;

pub(crate) use actions::RowAction;
pub(crate) use render::badge_color;
use rows::{CollapsedDirs, DirEntry, PathFilter, Row};

/// Eventos hacia la ventana.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitEvent {
    /// La sección suelta el foco (Esc): volver a la terminal.
    Dismiss,
    /// Abrir el asistente de commit en un modal.
    OpenCommit(Entity<CommitWizard>),
}

/// Acción destructiva pendiente de confirmar en la propia sección.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Confirm {
    /// Archivos con seguimiento cuyos cambios se descartan.
    tracked: Vec<String>,
    /// Archivos sin seguimiento que se borran.
    untracked: Vec<String>,
    /// Qué se descarta («src/main.rs», «3 archivos»).
    label: String,
}

/// Menú abierto con el teclado.
struct KeyboardMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

/// Vista de la sección.
pub(crate) struct GitView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    project: Option<ProjectId>,
    /// La sección está a la vista: solo entonces se lee `numstat`.
    active: bool,
    load: Option<GitLoad>,
    status: Option<Arc<Status>>,
    /// Revisión del estado de la que son las líneas `+/−`.
    stats_revision: Option<u64>,
    staged_stats: NumStat,
    worktree_stats: NumStat,
    stats_task: Option<Task<()>>,
    rows: Vec<Row>,
    /// Carpetas a las que apuntan las filas `Row::Dir`.
    dirs: Vec<DirEntry>,
    collapsed: HashSet<Group>,
    /// Carpetas plegadas en la vista en árbol.
    collapsed_dirs: CollapsedDirs,
    /// Vista en árbol (se guarda en la sesión).
    tree: bool,
    /// Clave de la fila seleccionada (`Row::key`).
    cursor: Option<String>,
    filter: Option<PathFilter>,
    /// Proyecto del filtro: se quita al cambiar de proyecto.
    filter_project: Option<ProjectId>,
    /// Filas con una orden en curso (y `"commit"`).
    busy: HashSet<String>,
    confirm: Option<Confirm>,
    menu: Option<KeyboardMenu>,
    /// Campo del mensaje de commit (se crea al pintar: necesita ventana).
    message: Option<Entity<InputState>>,
    /// Vaciar el campo en el próximo pintado (tras un commit).
    clear_message: bool,
    /// Asistente de commit (Conventional Commits); se crea al pintar.
    wizard: Option<Entity<CommitWizard>>,
    /// Selector de ramas abierto.
    branches: Option<Entity<BranchPicker>>,
    /// Grafo de commits (sección «Grafo»).
    graph: Entity<GitGraphView>,
    /// Límites de cada sección abierta en el último pintado (para el
    /// divisor arrastrable).
    section_bounds: Rc<RefCell<HashMap<Section, Bounds<Pixels>>>>,
}

/// Divisor entre secciones en arrastre: va encima de la sección abierta
/// `divider + 1`.
#[derive(Clone, Copy, Debug)]
struct SectionDrag {
    divider: usize,
}

impl std::fmt::Debug for GitView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitView")
            .field("project", &self.project)
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<GitEvent> for GitView {}

impl Focusable for GitView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl GitView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |this, _, cx| this.sync(cx)).detach();
        let graph = cx.new(|cx| GitGraphView::new(model.clone(), cx));
        cx.subscribe(&graph, |_, _, event, cx| match event {
            GitGraphEvent::Dismiss => cx.emit(GitEvent::Dismiss),
        })
        .detach();
        let mut view = Self {
            model,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            project: None,
            active: false,
            load: None,
            status: None,
            stats_revision: None,
            staged_stats: NumStat::new(),
            worktree_stats: NumStat::new(),
            stats_task: None,
            rows: Vec::new(),
            dirs: Vec::new(),
            collapsed_dirs: CollapsedDirs::new(),
            tree: false,
            collapsed: HashSet::new(),
            cursor: None,
            filter: None,
            filter_project: None,
            busy: HashSet::new(),
            confirm: None,
            menu: None,
            message: None,
            clear_message: false,
            wizard: None,
            branches: None,
            graph,
            section_bounds: Rc::default(),
        };
        view.sync(cx);
        view
    }

    /// Enfoca la lista para navegar con el teclado.
    pub(crate) fn focus_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_section_collapsed(Section::Changes, false, cx);
        if self.cursor.is_none() {
            self.cursor = self.first_file_key();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// `true` si el commit se escribe con el asistente.
    fn conventional(&self, cx: &App) -> bool {
        self.model.read(cx).config.git.conventional_commits
    }

    /// Enfoca el campo del mensaje de commit o, con el asistente, lo abre
    /// en un modal (que conserva el borrador entre aperturas).
    pub(crate) fn focus_commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.ensure_message(window, cx);
        if self.conventional(cx) {
            if let Some(wizard) = self.wizard.clone() {
                cx.emit(GitEvent::OpenCommit(wizard));
            }
        } else if let Some(input) = self.message.clone() {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    /// `true` si el campo libre tiene texto (con el asistente, siempre
    /// `false`: `git.commit` abre el modal y se confirma dentro).
    pub(crate) fn has_message(&self, cx: &App) -> bool {
        if self.conventional(cx) {
            return false;
        }
        self.message
            .as_ref()
            .is_some_and(|input| !input.read(cx).value().trim().is_empty())
    }

    /// Relee el estado ya.
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(project) = self.project {
            self.model
                .update(cx, |model, cx| model.refresh_git(project, cx));
        }
    }

    /// Muestra solo `paths` (rutas relativas al repo) con un chip `label`.
    pub(crate) fn set_filter(
        &mut self,
        project: ProjectId,
        paths: BTreeSet<String>,
        label: String,
        cx: &mut Context<'_, Self>,
    ) {
        self.filter = Some(PathFilter { paths, label });
        self.filter_project = Some(project);
        self.cursor = None;
        self.rebuild();
        cx.notify();
    }

    /// Quita el filtro de rutas.
    fn clear_filter(&mut self, cx: &mut Context<'_, Self>) {
        if self.filter.take().is_some() {
            self.rebuild();
            cx.notify();
        }
    }

    /// Sigue al proyecto actual, al estado del modelo y a la visibilidad.
    fn sync(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let alive = |id: ProjectId| model.workspace.project(id).is_some();
        let project = model
            .workspace
            .current_project()
            .or(self.project.filter(|id| alive(*id)))
            .or_else(|| model.workspace.projects().first().map(|project| project.id));
        let active = model.dock_visible() && model.dock_panel() == DockPanel::Git;
        let state = project.and_then(|id| model.git(id));
        let load = state.map(|state| state.load.clone());
        let status = state.and_then(|state| state.status.clone());
        let revision = state.map(|state| state.revision);
        let tree = model.git_tree_view();
        let graph_active = active && !model.git_collapsed_sections().contains(Section::Graph.id());

        if project != self.project {
            self.project = project;
            self.cursor = None;
            self.confirm = None;
            self.menu = None;
            self.branches = None;
            self.stats_revision = None;
            self.staged_stats.clear();
            self.worktree_stats.clear();
            self.busy.clear();
            self.collapsed_dirs.clear();
        }
        if self.filter.is_some() && self.filter_project != project {
            self.filter = None;
        }
        self.active = active;
        let changed = self.load != load
            || self.tree != tree
            || match (&self.status, &status) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            };
        if changed {
            self.tree = tree;
            self.load = load;
            self.status = status;
            self.rebuild();
            cx.notify();
        }
        if active && revision.is_some() && revision != self.stats_revision {
            self.stats_revision = revision;
            self.read_stats(cx);
        }
        self.graph
            .update(cx, |graph, cx| graph.set_context(project, graph_active, cx));
    }

    /// Enfoca el grafo (desplegándolo si hace falta).
    pub(crate) fn focus_graph(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_section_collapsed(Section::Graph, false, cx);
        self.graph
            .update(cx, |graph, cx| graph.focus_list(window, cx));
    }

    /// Alterna el grafo entre todas las ramas y «Automático».
    pub(crate) fn toggle_graph_scope(&mut self, cx: &mut Context<'_, Self>) {
        self.graph.update(cx, |graph, cx| graph.toggle_scope(cx));
    }

    /// ¿Está plegada la sección?
    fn section_collapsed(&self, section: Section, cx: &App) -> bool {
        self.model
            .read(cx)
            .git_collapsed_sections()
            .contains(section.id())
    }

    /// Pliega o despliega una sección (se guarda en la sesión).
    fn set_section_collapsed(
        &mut self,
        section: Section,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.model.update(cx, |model, cx| {
            model.set_git_section_collapsed(section.id(), collapsed, cx)
        });
        cx.notify();
    }

    fn toggle_section(&mut self, section: Section, cx: &mut Context<'_, Self>) {
        let collapsed = self.section_collapsed(section, cx);
        self.set_section_collapsed(section, !collapsed, cx);
    }

    /// Mueve el divisor `divider` a la altura `y` (coordenadas de ventana).
    fn drag_section(&mut self, divider: usize, y: Pixels, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let open = sections::open_sections(model.git_collapsed_sections());
        let weights = model.git_section_weights().clone();
        let (Some(above), Some(below)) = (open.get(divider), open.get(divider + 1)) else {
            return;
        };
        let bounds = self.section_bounds.borrow();
        let (Some(first), Some(second)) = (bounds.get(above), bounds.get(below)) else {
            return;
        };
        let pair_height = first.size.height + second.size.height;
        if pair_height <= Pixels::ZERO {
            return;
        }
        let fractions = sections::fractions(&weights, &open);
        let start: f32 = fractions[..divider].iter().sum();
        let pair = fractions[divider] + fractions[divider + 1];
        let ratio = (y - first.top()) / pair_height;
        let next = sections::drag(&fractions, divider, start + ratio * pair);
        let weights = sections::to_weights(&weights, &open, &next);
        drop(bounds);
        self.model
            .update(cx, |model, cx| model.set_git_section_weights(weights, cx));
        cx.notify();
    }

    /// Doble clic en un divisor: reparto predeterminado.
    fn reset_sections(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let open = sections::open_sections(model.git_collapsed_sections());
        let weights = sections::reset_weights(model.git_section_weights(), &open);
        self.model
            .update(cx, |model, cx| model.set_git_section_weights(weights, cx));
        cx.notify();
    }

    /// Lee las líneas `+/−` del índice y del árbol en segundo plano.
    fn read_stats(&mut self, cx: &mut Context<'_, Self>) {
        let Some(project) = self.project else {
            return;
        };
        let Some(repo) = self
            .model
            .read(cx)
            .git(project)
            .map(|state| state.repo().clone())
        else {
            return;
        };
        self.stats_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let staged = numstat::read(&repo, true, QUERY_TIMEOUT)?;
                    let worktree = numstat::read(&repo, false, QUERY_TIMEOUT)?;
                    Ok::<_, GitError>((staged, worktree))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != Some(project) {
                    return;
                }
                match result {
                    Ok((staged, worktree)) => {
                        this.staged_stats = staged;
                        this.worktree_stats = worktree;
                    }
                    Err(error) => tracing::debug!("sin numstat: {error}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Recalcula las filas.
    fn rebuild(&mut self) {
        let set = match &self.status {
            Some(status) => rows::build(
                status,
                &self.collapsed,
                &self.collapsed_dirs,
                self.filter.as_ref(),
                self.tree,
            ),
            None => rows::RowSet::default(),
        };
        self.rows = set.rows;
        self.dirs = set.dirs;
        // El cursor sobrevive si su fila sigue visible.
        if let (Some(cursor), Some(status)) = (&self.cursor, &self.status)
            && !self
                .rows
                .iter()
                .any(|row| &row.key(status, &self.dirs) == cursor)
        {
            self.cursor = None;
        }
    }

    /// Clave de una fila.
    fn row_key(&self, row: &Row) -> Option<String> {
        Some(row.key(self.status.as_ref()?, &self.dirs))
    }

    /// Ruta de la carpeta `dir` (de `Row::Dir`).
    pub(super) fn dir_path(&self, dir: usize) -> Option<&str> {
        self.dirs.get(dir).map(|dir| dir.path.as_str())
    }

    /// Alterna entre lista y árbol (se guarda en la sesión).
    pub(crate) fn toggle_tree(&mut self, cx: &mut Context<'_, Self>) {
        let tree = !self.tree;
        self.model
            .update(cx, |model, cx| model.set_git_tree_view(tree, cx));
    }

    fn first_file_key(&self) -> Option<String> {
        let row = self
            .rows
            .iter()
            .find(|row| matches!(row, Row::File { .. }))
            .or_else(|| self.rows.first())?;
        self.row_key(row)
    }

    fn cursor_row(&self) -> Option<(usize, Row)> {
        let cursor = self.cursor.as_deref()?;
        let status = self.status.as_ref()?;
        self.rows
            .iter()
            .position(|row| row.key(status, &self.dirs) == cursor)
            .map(|index| (index, self.rows[index]))
    }

    /// Fila padre de `index` (carpeta o grupo): la anterior con menos
    /// sangría.
    fn parent_row(&self, index: usize) -> Option<Row> {
        let depth = row_depth(self.rows.get(index)?);
        self.rows[..index]
            .iter()
            .rev()
            .find(|row| row_depth(row) < depth)
            .copied()
    }

    fn select(&mut self, key: String, cx: &mut Context<'_, Self>) {
        self.cursor = Some(key);
        cx.notify();
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let Some(status) = self.status.clone() else {
            return;
        };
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
        self.cursor = Some(self.rows[next].key(&status, &self.dirs));
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        cx.notify();
    }

    fn set_collapsed(&mut self, group: Group, collapsed: bool, cx: &mut Context<'_, Self>) {
        let changed = if collapsed {
            self.collapsed.insert(group)
        } else {
            self.collapsed.remove(&group)
        };
        if changed {
            self.rebuild();
            cx.notify();
        }
    }

    fn set_dir_collapsed(
        &mut self,
        group: Group,
        dir: usize,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(path) = self.dir_path(dir).map(str::to_owned) else {
            return;
        };
        let changed = if collapsed {
            self.collapsed_dirs.insert((group, path))
        } else {
            self.collapsed_dirs.remove(&(group, path))
        };
        if changed {
            self.rebuild();
            cx.notify();
        }
    }

    pub(super) fn toggle_dir(&mut self, group: Group, dir: usize, cx: &mut Context<'_, Self>) {
        let collapsed = self
            .dir_path(dir)
            .is_some_and(|path| self.collapsed_dirs.contains(&(group, path.to_owned())));
        self.set_dir_collapsed(group, dir, !collapsed, cx);
    }

    fn toggle_group(&mut self, group: Group, cx: &mut Context<'_, Self>) {
        let collapsed = self.collapsed.contains(&group);
        self.set_collapsed(group, !collapsed, cx);
    }

    /// ←: pliega el grupo o la carpeta, o sube a la fila padre.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        match row {
            Row::Group {
                group,
                expanded: true,
                ..
            } => self.set_collapsed(group, true, cx),
            Row::Dir {
                group,
                dir,
                expanded: true,
                ..
            } => self.set_dir_collapsed(group, dir, true, cx),
            Row::Dir { .. } | Row::File { .. } => {
                if let Some(key) = self.parent_row(index).and_then(|row| self.row_key(&row)) {
                    self.select(key, cx);
                }
            }
            Row::Group { .. } => {}
        }
    }

    /// →: despliega el grupo o la carpeta, o baja a su primer hijo.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        match self.cursor_row() {
            Some((_, Row::Group { expanded: true, .. } | Row::Dir { expanded: true, .. })) => {
                self.move_cursor(1, cx);
            }
            Some((_, Row::Group { group, .. })) => self.set_collapsed(group, false, cx),
            Some((_, Row::Dir { group, dir, .. })) => self.set_dir_collapsed(group, dir, false, cx),
            Some((_, Row::File { .. })) | None => {}
        }
    }

    /// Enter: diff del archivo, o plegar/desplegar el grupo. Con una
    /// confirmación abierta, la acepta.
    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.accept_confirm(cx);
            return;
        }
        match self.cursor_row() {
            Some((_, Row::Group { group, .. })) => self.toggle_group(group, cx),
            Some((_, Row::Dir { group, dir, .. })) => self.toggle_dir(group, dir, cx),
            Some((_, row @ Row::File { .. })) => self.run(row, RowAction::OpenDiff, window, cx),
            None => {}
        }
    }

    /// Acción de teclado sobre la fila seleccionada.
    fn run_on_cursor(
        &mut self,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some((_, row)) = self.cursor_row() {
            self.run(row, action, window, cx);
        }
    }

    /// Esc: cierra la confirmación, quita el filtro o devuelve el foco a la
    /// terminal.
    fn escape(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        } else {
            cx.emit(GitEvent::Dismiss);
        }
    }

    /// Crea el campo del mensaje de commit y el asistente la primera vez
    /// que se pinta (necesitan ventana).
    fn ensure_message(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.message.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Mensaje del commit"));
            cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.commit(window, cx);
                }
            })
            .detach();
            self.message = Some(input);
        }
        if self.wizard.is_none() {
            let wizard = cx.new(|cx| CommitWizard::new(window, cx));
            cx.subscribe_in(&wizard, window, |this, _, event, _, cx| match event {
                CommitWizardEvent::Submit(message) => this.submit(message.clone(), cx),
                // El modal lo cierra la ventana.
                CommitWizardEvent::Dismiss => {}
            })
            .detach();
            self.wizard = Some(wizard);
        }
    }

    /// Abre el selector de ramas (o lo cierra si ya está abierto y no se
    /// pide crear).
    pub(crate) fn open_branches(
        &mut self,
        create: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.project else {
            return;
        };
        if let Some(picker) = &self.branches {
            if create {
                picker.update(cx, |picker, cx| picker.focus_input(window, cx));
            } else {
                self.close_branches(window, cx);
            }
            return;
        }
        let model = self.model.clone();
        let picker = cx.new(|cx| BranchPicker::new(&model, project, create, window, cx));
        cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
            BranchPickerEvent::Dismiss => this.close_branches(window, cx),
            BranchPickerEvent::Chosen(choice) => {
                this.close_branches(window, cx);
                this.switch_branch(choice.clone(), cx);
            }
        })
        .detach();
        self.branches = Some(picker);
        cx.notify();
    }

    /// Cierra el selector de ramas y devuelve el foco a la lista.
    fn close_branches(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.branches.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }
}

/// Sangría de una fila (0 en los grupos).
fn row_depth(row: &Row) -> u16 {
    match row {
        Row::Group { .. } => 0,
        Row::Dir { depth, .. } | Row::File { depth, .. } => *depth,
    }
}
