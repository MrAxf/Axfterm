//! Git del proyecto actual (sección del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, como el explorador. El estado
//! (rama y archivos) lo mantiene el modelo para todas las vistas; esta
//! sección añade las líneas `+/−` de cada archivo (`numstat`), que solo se
//! leen con la sección a la vista y cuando el estado cambia.
//!
//! - `rows`: filas (grupos plegables, carpetas y archivos) y filtro de rutas.
//! - `cursor`: selección, plegado y teclas de la lista.
//! - `actions`: preparar, quitar, descartar, diff, ramas y remotos.
//! - `confirm`: confirmación de un descarte.
//! - `drafts`: borradores de commit por proyecto y el propio commit.
//! - `stats`: líneas `+/−` por archivo.
//! - `menu`: menú contextual (clic derecho, `⋯` y teclado).
//! - `branch_card` y `branch_picker`: rama actual y su selector.
//! - `commit_box` y `commit_wizard`: botón o campo de commit y asistente
//!   de Conventional Commits.
//! - `graph`: grafo de commits (vista propia).
//! - `sections` y `stack`: reparto del alto entre «Cambios» y «Grafo».
//! - `row`, `parts` y `render`: filas, piezas pequeñas y conjunto.

mod actions;
mod branch_card;
mod branch_picker;
mod commit_box;
mod commit_wizard;
mod confirm;
mod cursor;
mod drafts;
mod graph;
mod menu;
mod parts;
mod render;
mod row;
mod rows;
mod sections;
mod stack;
mod stats;
#[cfg(feature = "studio")]
mod studio;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use axf_git::{Group, LineStat, Status};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels,
    Point, Subscription, UniformListScrollHandle, Window,
};
use axf_workspace::{ProjectId, TabId};

use crate::model::{AppModel, GitLoad, ModelEvent};
use crate::right_dock::DockPanel;
use branch_picker::{BranchPicker, BranchPickerEvent};
#[cfg(feature = "studio")]
pub(crate) use commit_wizard::StudioStep;
pub(crate) use commit_wizard::{CommitWizard, CommitWizardEvent};
use confirm::Confirm;
use drafts::CommitDraft;
use graph::{GitGraphEvent, GitGraphView};
use sections::Section;
use stats::Stats;

pub(crate) use actions::RowAction;
pub(crate) use parts::badge_color;
use rows::{CollapsedDirs, DirEntry, PathFilter, Row};
#[cfg(feature = "studio")]
pub(crate) use studio::StudioGit;

/// Eventos hacia la ventana.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitEvent {
    /// La sección suelta el foco (Esc): volver a la terminal.
    Dismiss,
    /// Abrir el asistente de commit en un modal.
    OpenCommit(Entity<CommitWizard>),
}

/// Filtro a lo que tocó el agente de una pestaña; sigue a sus cambios.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AgentFilter {
    project: ProjectId,
    tab: TabId,
    paths: PathFilter,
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
    /// La sección está a la vista: solo entonces se leen las líneas.
    active: bool,
    load: Option<GitLoad>,
    status: Option<Arc<Status>>,
    stats: Stats,
    rows: Vec<Row>,
    /// Carpetas a las que apuntan las filas `Row::Dir`.
    dirs: Vec<DirEntry>,
    /// Archivos que se ven (sin repetir) y sus líneas en total.
    shown: usize,
    total: LineStat,
    collapsed: HashSet<Group>,
    /// Carpetas plegadas en la vista en árbol.
    collapsed_dirs: CollapsedDirs,
    /// Vista en árbol (se guarda en la sesión).
    tree: bool,
    /// Clave de la fila seleccionada (`Row::key`) y dónde estaba.
    cursor: Option<String>,
    cursor_index: usize,
    /// Fila bajo el ratón: enseña sus acciones en vez de las líneas.
    hovered: Option<usize>,
    filter: Option<AgentFilter>,
    /// Órdenes en curso: la clave de su fila o el nombre de la orden.
    busy: HashSet<(ProjectId, String)>,
    confirm: Option<Confirm>,
    menu: Option<KeyboardMenu>,
    drafts: HashMap<ProjectId, CommitDraft>,
    /// Selector de ramas abierto.
    branches: Option<Entity<BranchPicker>>,
    /// Límites de la tarjeta de rama en el último pintado.
    branch_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Grafo de commits (sección «Grafo»).
    graph: Entity<GitGraphView>,
    /// Límites de cada sección abierta en el último pintado (para el
    /// divisor arrastrable).
    section_bounds: Rc<RefCell<HashMap<Section, Bounds<Pixels>>>>,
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
        cx.subscribe(&model, |this, _, event, cx| {
            if let ModelEvent::GitRead(project) = event
                && this.active
                && this.project == Some(*project)
            {
                this.request_stats(cx);
            }
        })
        .detach();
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
            stats: Stats::default(),
            rows: Vec::new(),
            dirs: Vec::new(),
            shown: 0,
            total: LineStat::default(),
            collapsed: HashSet::new(),
            collapsed_dirs: CollapsedDirs::new(),
            tree: false,
            cursor: None,
            cursor_index: 0,
            hovered: None,
            filter: None,
            busy: HashSet::new(),
            confirm: None,
            menu: None,
            drafts: HashMap::new(),
            branches: None,
            branch_bounds: Rc::default(),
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
            self.settle_cursor();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Relee ya el estado y el historial.
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(project) = self.project {
            self.model
                .update(cx, |model, cx| model.refresh_git_history(project, cx));
        }
    }

    /// Muestra solo lo que tocó el agente de `tab` (`label`, su nombre).
    pub(crate) fn show_agent(&mut self, tab: TabId, label: String, cx: &mut Context<'_, Self>) {
        let Some((project, paths)) = self
            .model
            .read(cx)
            .agent_changes(tab)
            .map(|changes| (changes.project, changes.touched.paths()))
        else {
            return;
        };
        self.set_section_collapsed(Section::Changes, false, cx);
        self.filter = Some(AgentFilter {
            project,
            tab,
            paths: PathFilter { paths, label },
        });
        self.cursor = None;
        self.sync(cx);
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

    /// Rutas a las que se limita la lista.
    fn path_filter(&self) -> Option<&PathFilter> {
        self.filter.as_ref().map(|filter| &filter.paths)
    }

    /// El filtro sigue a su agente: rutas nuevas, y fuera si se cierra la
    /// pestaña o se cambia de proyecto. Devuelve si cambió.
    fn sync_filter(&mut self, cx: &App) -> bool {
        let Some(filter) = &mut self.filter else {
            return false;
        };
        let model = self.model.read(cx);
        if self.project != Some(filter.project) || model.workspace.tab(filter.tab).is_none() {
            self.filter = None;
            return true;
        }
        let paths = model
            .agent_changes(filter.tab)
            .map(|changes| changes.touched.paths())
            .unwrap_or_default();
        let changed = paths != filter.paths.paths;
        if changed {
            filter.paths.paths = paths;
        }
        changed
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
        let tree = model.git_tree_view();
        let graph_active = active && !model.git_collapsed_sections().contains(Section::Graph.id());
        self.drafts.retain(|id, _| alive(*id));

        if project != self.project {
            self.project = project;
            self.cursor = None;
            self.confirm = None;
            self.menu = None;
            self.branches = None;
            self.hovered = None;
            self.stats = Stats::default();
            self.collapsed_dirs.clear();
        }
        let shown = active && !self.active;
        self.active = active;
        let status_changed = match (&self.status, &status) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            (None, None) => false,
            _ => true,
        };
        let filter_changed = self.sync_filter(cx);
        if self.load != load || self.tree != tree || status_changed || filter_changed {
            self.tree = tree;
            self.load = load;
            self.status = status;
            if let (Some(confirm), Some(status)) = (&mut self.confirm, &self.status)
                && !confirm.retain(status)
            {
                self.confirm = None;
            }
            self.rebuild();
            cx.notify();
        }
        self.push_commit_context(cx);
        if active && self.status.is_some() && (shown || self.stats.is_unread() && status_changed) {
            self.request_stats(cx);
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

    /// Recalcula las filas.
    fn rebuild(&mut self) {
        let set = match &self.status {
            Some(status) => rows::build(
                status,
                &self.collapsed,
                &self.collapsed_dirs,
                self.path_filter(),
                self.tree,
            ),
            None => rows::RowSet::default(),
        };
        self.rows = set.rows;
        self.dirs = set.dirs;
        self.hovered = None;
        self.settle_cursor();
        self.count_shown();
    }

    /// Recalcula el contador y el total de líneas de la cabecera.
    fn count_shown(&mut self) {
        let filter = self.path_filter();
        let (mut shown, mut total) = (0, LineStat::default());
        for file in self.status.iter().flat_map(|status| &status.files) {
            if filter.is_none_or(|filter| filter.allows(file)) {
                shown += 1;
                total = file
                    .groups()
                    .into_iter()
                    .filter_map(|group| self.stats.of(group, file))
                    .fold(total, LineStat::plus);
            }
        }
        self.shown = shown;
        self.total = total;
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
        if let Some(picker) = self.branches.take() {
            // Un clic fuera ya ha movido el foco: no se le quita.
            if picker.read(cx).is_focused(window, cx) {
                window.focus(&self.focus, cx);
            }
            cx.notify();
        }
    }
}
