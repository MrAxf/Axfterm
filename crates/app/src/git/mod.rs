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
//! - `render`: cabecera, commit, confirmación, filas y estados vacíos.

mod actions;
mod branch_picker;
mod commit_wizard;
mod menu;
mod render;
mod rows;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use axf_git::cli::QUERY_TIMEOUT;
use axf_git::{GitError, Group, NumStat, Status, numstat};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point,
    ScrollStrategy, Subscription, Task, UniformListScrollHandle, Window,
};
use axf_workspace::ProjectId;

use crate::model::{AppModel, GitLoad};
use crate::right_dock::DockPanel;
use branch_picker::{BranchPicker, BranchPickerEvent};
pub(crate) use commit_wizard::{CommitWizard, CommitWizardEvent};

pub(crate) use actions::RowAction;
pub(crate) use render::badge_color;
use rows::{PathFilter, Row};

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
    collapsed: HashSet<Group>,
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
        };
        view.sync(cx);
        view
    }

    /// Enfoca la lista para navegar con el teclado.
    pub(crate) fn focus_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
        }
        if self.filter.is_some() && self.filter_project != project {
            self.filter = None;
        }
        self.active = active;
        let changed = self.load != load
            || match (&self.status, &status) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            };
        if changed {
            self.load = load;
            self.status = status;
            self.rebuild();
            cx.notify();
        }
        if active && revision.is_some() && revision != self.stats_revision {
            self.stats_revision = revision;
            self.read_stats(cx);
        }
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
        self.rows = match &self.status {
            Some(status) => rows::build(status, &self.collapsed, self.filter.as_ref()),
            None => Vec::new(),
        };
        // El cursor sobrevive si su fila sigue visible.
        if let (Some(cursor), Some(status)) = (&self.cursor, &self.status)
            && !self.rows.iter().any(|row| &row.key(status) == cursor)
        {
            self.cursor = None;
        }
    }

    fn first_file_key(&self) -> Option<String> {
        let status = self.status.as_ref()?;
        self.rows
            .iter()
            .find(|row| matches!(row, Row::File { .. }))
            .or_else(|| self.rows.first())
            .map(|row| row.key(status))
    }

    fn cursor_row(&self) -> Option<(usize, Row)> {
        let cursor = self.cursor.as_deref()?;
        let status = self.status.as_ref()?;
        self.rows
            .iter()
            .position(|row| row.key(status) == cursor)
            .map(|index| (index, self.rows[index]))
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
        self.cursor = Some(self.rows[next].key(&status));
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

    fn toggle_group(&mut self, group: Group, cx: &mut Context<'_, Self>) {
        let collapsed = self.collapsed.contains(&group);
        self.set_collapsed(group, !collapsed, cx);
    }

    /// ←: pliega el grupo o sube a él desde un archivo.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some((_, row)) = self.cursor_row() else {
            return;
        };
        match row {
            Row::Group {
                group,
                expanded: true,
                ..
            } => self.set_collapsed(group, true, cx),
            Row::File { group, .. } => self.select(format!("g:{}", group.id()), cx),
            Row::Group { .. } => {}
        }
    }

    /// →: despliega el grupo o baja a su primer archivo.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((
            _,
            Row::Group {
                group, expanded, ..
            },
        )) = self.cursor_row()
        {
            if expanded {
                self.move_cursor(1, cx);
            } else {
                self.set_collapsed(group, false, cx);
            }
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
