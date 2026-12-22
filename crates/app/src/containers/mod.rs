//! Contenedores del proyecto actual (sección del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, como el explorador. Mientras la
//! sección está a la vista relee la lista del CLI en segundo plano (`ps` +
//! `inspect`); si Docker no responde muestra el motivo y reintenta con
//! espera creciente. Cada contenedor pertenece a un proyecto por el proceso
//! del CLI que lo creó, por la carpeta de Compose o por sus montajes
//! (`axf_containers::ownership`), y los stacks de Compose se agrupan en
//! árbol.
//!
//! - `compose_card`: tarjeta del Compose del proyecto.
//! - `actions`: qué hace cada acción sobre un contenedor o un stack.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `render`: cabecera, filtro, confirmación y estados vacíos.
//! - `row`: filas de un stack y de un contenedor.

mod actions;
mod compose_card;
mod menu;
mod render;
mod row;
#[cfg(feature = "studio")]
mod studio;

use std::collections::{BTreeSet, HashSet};
use std::time::Duration;

use axf_containers::ownership::{self, OwnerSource};
use axf_containers::tree::{self, Row};
use axf_containers::{CliError, Container, Engine, compose, inspect};
use axf_files::ProjectLocation;
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, ScrollHandle,
    Subscription, Task, Window,
};
use axf_workspace::ProjectId;

use crate::model::AppModel;
use crate::right_dock::DockPanel;
use crate::right_dock::filter::{FilterHost, ListFilter, Scope};

pub(crate) use actions::RowAction;
#[cfg(feature = "studio")]
pub(crate) use studio::{StudioContainers, studio_containers};

/// Espera máxima entre reintentos con Docker caído.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContainersEvent {
    /// La sección suelta el foco (Esc): volver a la terminal.
    Dismiss,
}

/// Estado de la última lectura.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Load {
    /// Aún no se ha leído (sección oculta o sin proyecto).
    Idle,
    /// Primera lectura en curso.
    Loading,
    /// Lista válida.
    Ready,
    /// El CLI falló: se muestra el motivo y se reintenta.
    Unavailable(CliError),
}

/// Sobre qué actúa una fila.
#[derive(Clone, Debug)]
pub(crate) enum Target {
    /// Un contenedor y su proyecto, si se conoce.
    Container {
        container: Box<Container>,
        owner: Option<ProjectId>,
    },
    /// Un stack de Compose.
    Stack(String),
}

/// Acción destructiva pendiente de confirmar en la propia sección.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirm {
    /// `rm -f` de un contenedor.
    Remove { id: String, name: String },
    /// `compose down` de un stack o, sin nombre, del proyecto.
    ComposeDown { stack: Option<String> },
}

/// Menú abierto con el teclado.
struct KeyboardMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

/// ¿Coincide con la consulta (normalizada)? Busca en nombre, servicio,
/// stack, imagen, puertos, estado y proyecto.
fn matches(container: &Container, project: Option<&str>, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let status = container.status_text();
    let ports: Vec<String> = container.ports.iter().map(|port| port.label()).collect();
    [
        container.name.as_str(),
        container.display_name(),
        container.image.as_str(),
        status.as_str(),
    ]
    .into_iter()
    .chain(project)
    .chain(container.compose.as_ref().map(|info| info.project.as_str()))
    .chain(ports.iter().map(String::as_str))
    .any(|text| axf_files::name_matches(text, query))
}

/// Vista de la sección.
pub(crate) struct ContainersView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    project: Option<ProjectId>,
    location: Option<ProjectLocation>,
    engine: Option<Engine>,
    /// La sección está a la vista: solo entonces se sondea.
    active: bool,
    refresh: Duration,
    load: Load,
    /// Todos los contenedores del engine.
    containers: Vec<Container>,
    /// Proyecto de cada contenedor de `containers`.
    owners: Vec<Option<(ProjectId, OwnerSource)>>,
    /// Contenedores visibles (del proyecto o todos) y su proyecto.
    shown: Vec<Container>,
    shown_owners: Vec<Option<ProjectId>>,
    rows: Vec<Row>,
    /// Clave de la fila seleccionada (`Row::key`).
    cursor: Option<String>,
    show_all: bool,
    scope: Scope,
    filter: ListFilter,
    /// Fila bajo el ratón.
    hovered: Option<usize>,
    /// Studio: datos de muestra, sin sondeo.
    #[cfg(feature = "studio")]
    frozen: bool,
    compose_file: Option<&'static str>,
    /// Invalida las lecturas en curso al cambiar de proyecto o engine.
    generation: u64,
    poll: Option<Task<()>>,
    backoff: Duration,
    /// Filas con una orden en curso (muestran un spinner).
    busy: HashSet<String>,
    confirm: Option<Confirm>,
    menu: Option<KeyboardMenu>,
}

impl std::fmt::Debug for ContainersView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContainersView")
            .field("project", &self.project)
            .field("containers", &self.containers.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ContainersEvent> for ContainersView {}

impl Focusable for ContainersView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ContainersView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |this, _, cx| this.sync(cx)).detach();
        let mut view = Self {
            model,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            project: None,
            location: None,
            engine: None,
            active: false,
            refresh: Duration::from_secs(3),
            load: Load::Idle,
            containers: Vec::new(),
            owners: Vec::new(),
            shown: Vec::new(),
            shown_owners: Vec::new(),
            rows: Vec::new(),
            cursor: None,
            show_all: false,
            scope: Scope {
                all: false,
                own: 0,
                total: 0,
            },
            filter: ListFilter::default(),
            hovered: None,
            #[cfg(feature = "studio")]
            frozen: false,
            compose_file: None,
            generation: 0,
            poll: None,
            backoff: Duration::ZERO,
            busy: HashSet::new(),
            confirm: None,
            menu: None,
        };
        view.sync(cx);
        view
    }

    /// Enfoca la lista para navegar con el teclado.
    pub(crate) fn focus_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.cursor.is_none() {
            self.cursor = self.rows.first().map(|row| row.key(&self.shown));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Relee la lista ya (y el fichero Compose).
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.backoff = Duration::ZERO;
        self.detect_compose(cx);
        if self.active {
            self.start_poll(cx);
        }
    }

    /// Alterna entre los contenedores del proyecto y todos.
    pub(crate) fn toggle_all(&mut self, cx: &mut Context<'_, Self>) {
        self.set_scope(!self.show_all, cx);
    }

    /// Sigue al proyecto actual, a `[containers]` y a la visibilidad.
    fn sync(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let alive = |id: ProjectId| model.workspace.project(id).is_some();
        let project = model
            .workspace
            .current_project()
            .or(self.project.filter(|id| alive(*id)))
            .or_else(|| model.workspace.projects().first().map(|project| project.id));
        let location = project.and_then(|id| model.project_location(id));
        let engine = project.and_then(|id| model.container_engine(id));
        let active =
            engine.is_some() && model.dock_visible() && model.dock_panel() == DockPanel::Containers;
        let refresh = Duration::from_millis(model.config.containers.refresh_ms);

        let switched = project != self.project || engine != self.engine;
        if switched {
            let same_engine = engine == self.engine;
            self.project = project;
            self.location = location;
            self.engine = engine;
            self.cursor = None;
            self.confirm = None;
            self.menu = None;
            self.compose_file = None;
            self.filter.reset();
            if !same_engine {
                self.containers.clear();
                self.owners.clear();
                self.load = Load::Idle;
            }
            if active {
                self.detect_compose(cx);
            }
        }
        if switched || active != self.active || refresh != self.refresh {
            let wake = active && !self.active;
            self.active = active;
            self.refresh = refresh;
            if active {
                if wake {
                    self.detect_compose(cx);
                }
                self.start_poll(cx);
            } else {
                self.stop_poll();
            }
        }
        self.rebuild(cx);
    }

    fn stop_poll(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.poll = None;
    }

    /// (Re)arranca el sondeo: lee ya y luego cada `refresh` (o con espera
    /// creciente si el CLI falla).
    fn start_poll(&mut self, cx: &mut Context<'_, Self>) {
        #[cfg(feature = "studio")]
        if self.frozen {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let Some(engine) = self.engine.clone() else {
            self.poll = None;
            return;
        };
        if self.load == Load::Idle {
            self.load = Load::Loading;
        }
        let generation = self.generation;
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let query = engine.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { inspect::list(&query) })
                    .await;
                let next = this.update(cx, |this, cx| this.apply_list(generation, result, cx));
                let Ok(Some(next)) = next else {
                    break;
                };
                cx.background_executor().timer(next).await;
            }
        }));
        cx.notify();
    }

    /// Aplica una lectura y devuelve la espera hasta la siguiente (`None`
    /// detiene el bucle: la lectura es de otra generación).
    fn apply_list(
        &mut self,
        generation: u64,
        result: Result<Vec<Container>, CliError>,
        cx: &mut Context<'_, Self>,
    ) -> Option<Duration> {
        if generation != self.generation {
            return None;
        }
        let next = match result {
            Ok(containers) => {
                self.load = Load::Ready;
                self.backoff = Duration::ZERO;
                if let Some(engine) = self.engine.clone() {
                    self.model.update(cx, |model, cx| {
                        model.attribute_containers(&engine, &containers, cx);
                    });
                }
                self.containers = containers;
                self.refresh
            }
            Err(error) => {
                if self.load != Load::Unavailable(error.clone()) {
                    tracing::info!("contenedores no disponibles: {error}");
                }
                self.load = Load::Unavailable(error);
                self.containers.clear();
                self.backoff = (self.backoff * 2).clamp(self.refresh, MAX_BACKOFF);
                self.backoff
            }
        };
        self.rebuild(cx);
        cx.notify();
        Some(next)
    }

    /// ¿Algún contenedor del proyecto actual se ha caído en la última
    /// lectura? (aviso del raíl; solo se sondea con la sección a la vista).
    pub(crate) fn has_failing(&self) -> bool {
        let Some(project) = self.project else {
            return false;
        };
        self.containers
            .iter()
            .zip(&self.owners)
            .any(|(container, owner)| {
                owner.is_some_and(|(owner, _)| owner == project) && container.is_failing()
            })
    }

    /// Recalcula pertenencia, filtro y filas.
    fn rebuild(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let roots = model.container_roots();
        self.owners = self
            .containers
            .iter()
            .map(|container| {
                ownership::resolve(container, &roots, model.container_owner(&container.id))
            })
            .collect();
        self.shown.clear();
        self.shown_owners.clear();
        self.scope = Scope {
            all: self.show_all,
            own: 0,
            total: 0,
        };
        let query = self.filter.query();
        let show_stopped = model.config.containers.show_stopped;
        for (container, owner) in self.containers.iter().zip(&self.owners) {
            let owner = owner.map(|(project, _)| project);
            let project = owner.and_then(|id| model.workspace.project(id));
            if !matches(
                container,
                project.map(|project| project.name.as_str()),
                query,
            ) {
                continue;
            }
            let own = owner.is_some() && owner == self.project;
            if show_stopped || container.state.is_active() {
                self.scope.total += 1;
                self.scope.own += usize::from(own);
            }
            if self.show_all || own {
                self.shown.push(container.clone());
                self.shown_owners.push(owner);
            }
        }
        // Filtrando se ve todo desplegado.
        let none = BTreeSet::new();
        let collapsed = if query.is_empty() {
            model.collapsed_stacks()
        } else {
            &none
        };
        self.rows = tree::rows(&self.shown, collapsed, show_stopped);
        // El cursor sobrevive si su fila sigue visible.
        if let Some(cursor) = &self.cursor
            && !self.rows.iter().any(|row| &row.key(&self.shown) == cursor)
        {
            self.cursor = None;
        }
    }

    /// Busca el fichero Compose de la raíz en segundo plano.
    fn detect_compose(&mut self, cx: &mut Context<'_, Self>) {
        #[cfg(feature = "studio")]
        if self.frozen {
            return;
        }
        let (Some(location), Some(project)) = (self.location.clone(), self.project) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { compose::detect(&location) })
                .await;
            this.update(cx, |this, cx| {
                if this.project == Some(project) && this.compose_file != found {
                    this.compose_file = found;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Qué representa una fila.
    fn target(&self, row: &Row) -> Option<Target> {
        match row {
            Row::Stack { name, .. } => Some(Target::Stack(name.clone())),
            Row::Container { index, .. } => Some(Target::Container {
                container: Box::new(self.shown.get(*index)?.clone()),
                owner: self.shown_owners.get(*index).copied().flatten(),
            }),
        }
    }

    fn cursor_row(&self) -> Option<(usize, Row)> {
        let cursor = self.cursor.as_deref()?;
        self.rows
            .iter()
            .position(|row| row.key(&self.shown) == cursor)
            .map(|index| (index, self.rows[index].clone()))
    }

    fn cursor_target(&self) -> Option<Target> {
        self.cursor_row().and_then(|(_, row)| self.target(&row))
    }

    fn select(&mut self, key: String, cx: &mut Context<'_, Self>) {
        self.cursor = Some(key);
        cx.notify();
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
        self.cursor = Some(self.rows[next].key(&self.shown));
        self.scroll.scroll_to_item(next);
        cx.notify();
    }

    fn set_collapsed(&mut self, stack: &str, collapsed: bool, cx: &mut Context<'_, Self>) {
        // Filtrando están todos desplegados.
        if !self.filter.query().is_empty() {
            return;
        }
        let stack = stack.to_owned();
        self.model.update(cx, |model, cx| {
            model.set_stack_collapsed(&stack, collapsed, cx)
        });
    }

    fn toggle_stack(&mut self, stack: &str, cx: &mut Context<'_, Self>) {
        let collapsed = self.model.read(cx).collapsed_stacks().contains(stack);
        self.set_collapsed(stack, !collapsed, cx);
    }

    /// ←: pliega el stack o sube a él desde un servicio.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        match row {
            Row::Stack { name, expanded, .. } if expanded => self.set_collapsed(&name, true, cx),
            Row::Container { depth: 1, .. } => {
                let parent = self.rows[..index]
                    .iter()
                    .rev()
                    .find(|row| matches!(row, Row::Stack { .. }))
                    .map(|row| row.key(&self.shown));
                if let Some(parent) = parent {
                    self.select(parent, cx);
                }
            }
            _ => {}
        }
    }

    /// →: despliega el stack o baja a su primer servicio.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        if let Some((_, Row::Stack { name, expanded, .. })) = self.cursor_row() {
            if expanded {
                self.move_cursor(1, cx);
            } else {
                self.set_collapsed(&name, false, cx);
            }
        }
    }

    /// Enter: logs del contenedor, o plegar/desplegar el stack. Con una
    /// confirmación abierta, la acepta.
    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.accept_confirm(window, cx);
            return;
        }
        match self.cursor_target() {
            Some(Target::Stack(name)) => self.toggle_stack(&name, cx),
            Some(target) => self.run(target, RowAction::Logs, window, cx),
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
        if let Some(target) = self.cursor_target() {
            self.run(target, action, window, cx);
        }
    }

    /// Esc: cierra la confirmación o devuelve el foco a la terminal.
    fn escape(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        } else {
            cx.emit(ContainersEvent::Dismiss);
        }
    }
}

impl FilterHost for ContainersView {
    const ID: &'static str = "containers";
    const PLACEHOLDER: &'static str = "Filtrar contenedores…";

    fn filter(&self) -> &ListFilter {
        &self.filter
    }

    fn filter_mut(&mut self) -> &mut ListFilter {
        &mut self.filter
    }

    fn filter_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.hovered = None;
        self.rebuild(cx);
    }

    fn focus_rows(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_list(window, cx);
    }

    fn set_scope(&mut self, all: bool, cx: &mut Context<'_, Self>) {
        self.show_all = all;
        self.hovered = None;
        self.rebuild(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_containers::{ComposeInfo, ContainerState, PortBinding};

    #[test]
    fn the_filter_looks_at_names_image_ports_state_and_project() {
        let container = Container {
            id: "id".into(),
            name: "shop-db-1".into(),
            image: "postgres:17".into(),
            state: ContainerState::Paused,
            exit_code: None,
            health: None,
            created: None,
            ports: vec![PortBinding {
                host_port: 5433,
                container_port: 5432,
                protocol: "tcp".into(),
                host_ip: String::new(),
            }],
            binds: Vec::new(),
            compose: Some(ComposeInfo {
                project: "tienda".into(),
                service: "db".into(),
                ..ComposeInfo::default()
            }),
        };
        for query in [
            "", "shop-db", "postgres", "5433", "tienda", "pausa", "atlas",
        ] {
            assert!(matches(&container, Some("atlas"), query), "{query}");
        }
        assert!(!matches(&container, None, "atlas"));
    }
}
