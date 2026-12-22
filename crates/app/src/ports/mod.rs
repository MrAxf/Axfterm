//! Puertos TCP en escucha (sección del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, como el explorador. Mientras la
//! sección está a la vista relee la tabla de sockets del sistema en segundo
//! plano. Un puerto pertenece al proyecto si su proceso desciende de una de
//! sus terminales o trabaja en su carpeta; «todos» muestra los del sistema
//! entero (sin los procesos del sistema, salvo `ports.show_system`).
//!
//! Los servidores de WSL escuchan en la red de Linux: se leen dentro de cada
//! distro con un proyecto abierto (con pestañas, para no arrancar una distro
//! parada) y se atribuyen por su carpeta de trabajo. El `wslrelay.exe` que
//! los reenvía en Windows se oculta cuando ya se ve el puerto de la distro.
//!
//! Los puertos de los contenedores los abre un relé sin proyecto: se leen
//! también del CLI de contenedores (`published`), cada engine en su propio
//! bucle para que uno lento o parado no retrase la tabla de sockets.
//!
//! - `actions`: qué hace cada acción sobre un puerto.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `published`: puertos de los contenedores y su mezcla con los sockets.
//! - `render`: cabecera, filtro, confirmación y estados vacíos.
//! - `row`: fila de un puerto y de un grupo.
//! - `rows`: datos de una fila, filtro y grupos de «Todos».

mod actions;
mod menu;
mod published;
mod render;
mod row;
mod rows;
#[cfg(feature = "studio")]
mod studio;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use axf_containers::ownership::{self, Root, owner_of_path};
use axf_containers::{CliError, Container, Engine, inspect};
use axf_ports::wsl::{WslProcess, WslScan};
use axf_ports::{Listener, PortEntry, PortsError, system};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, ScrollHandle,
    Subscription, Task, Window,
};
use axf_workspace::ProjectId;

use crate::model::{AppModel, PortOwner};
use crate::right_dock::DockPanel;
use crate::right_dock::filter::{FilterHost, ListFilter, Scope};

pub(crate) use actions::RowAction;
pub(crate) use rows::PortRow;
use rows::{Group, Item, grouped};
#[cfg(feature = "studio")]
pub(crate) use studio::StudioPorts;

/// Espera máxima entre reintentos si la tabla no se puede leer.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortsEvent {
    /// La sección suelta el foco (Esc): volver a la terminal.
    Dismiss,
}

/// Estado de la última lectura.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Load {
    /// Aún no se ha leído (sección oculta o desactivada).
    Idle,
    /// Primera lectura en curso.
    Loading,
    /// Lista válida.
    Ready,
    /// La lectura falló: se muestra el motivo y se reintenta.
    Unavailable(PortsError),
}

/// Acción destructiva pendiente de confirmar en la propia sección.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirm {
    /// Cerrar el proceso dueño de un puerto (y sus descendientes).
    Kill {
        key: String,
        pid: u32,
        /// Distro WSL del proceso, si no es de Windows.
        distro: Option<String>,
        label: String,
    },
}

/// Puertos leídos dentro de una distro WSL.
#[derive(Clone, Debug)]
struct DistroPorts {
    distro: String,
    entries: Vec<PortEntry>,
    processes: HashMap<u32, WslProcess>,
}

/// Una lectura completa: Windows y cada distro (su fallo no tumba el resto).
type Reading = (
    Result<Vec<Listener>, PortsError>,
    Vec<(String, Result<WslScan, PortsError>)>,
);

/// Menú abierto con el teclado.
struct KeyboardMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

/// Vista de la sección.
pub(crate) struct PortsView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    project: Option<ProjectId>,
    enabled: bool,
    /// La sección está a la vista: solo entonces se sondea.
    active: bool,
    refresh: Duration,
    load: Load,
    /// Todos los puertos de Windows de la última lectura.
    entries: Vec<PortEntry>,
    /// Distros WSL que se consultan (proyectos WSL con pestañas).
    distros: Vec<String>,
    /// Puertos de cada distro de la última lectura.
    wsl: Vec<DistroPorts>,
    /// Engines de los proyectos abiertos y la última lectura de cada uno.
    engines: Vec<Engine>,
    containers: Vec<(Engine, Vec<Container>)>,
    /// Todos los puertos, del proyecto o no.
    rows: Vec<PortRow>,
    /// Filas visibles con el alcance, el filtro y los grupos plegados.
    items: Vec<Item>,
    scope: Scope,
    filter: ListFilter,
    collapsed: HashSet<Group>,
    /// Fila bajo el ratón.
    hovered: Option<usize>,
    /// Studio: sockets de muestra en lugar de los del equipo, sin sondeo.
    #[cfg(feature = "studio")]
    sample: Option<Vec<PortRow>>,
    /// Clave de la fila seleccionada ([`Item::key`]).
    cursor: Option<String>,
    show_all: bool,
    /// Invalida las lecturas en curso al ocultarse o refrescar.
    generation: u64,
    poll: Option<Task<()>>,
    container_polls: Vec<Task<()>>,
    backoff: Duration,
    /// Filas con un cierre en curso (muestran un spinner).
    busy: HashSet<String>,
    confirm: Option<Confirm>,
    menu: Option<KeyboardMenu>,
}

impl std::fmt::Debug for PortsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortsView")
            .field("project", &self.project)
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<PortsEvent> for PortsView {}

impl Focusable for PortsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PortsView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |this, _, cx| this.sync(cx)).detach();
        let mut view = Self {
            model,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            project: None,
            enabled: false,
            active: false,
            refresh: Duration::from_secs(3),
            load: Load::Idle,
            entries: Vec::new(),
            distros: Vec::new(),
            wsl: Vec::new(),
            engines: Vec::new(),
            containers: Vec::new(),
            rows: Vec::new(),
            items: Vec::new(),
            scope: Scope {
                all: false,
                own: 0,
                total: 0,
            },
            filter: ListFilter::default(),
            collapsed: HashSet::new(),
            hovered: None,
            #[cfg(feature = "studio")]
            sample: None,
            cursor: None,
            show_all: false,
            generation: 0,
            poll: None,
            container_polls: Vec::new(),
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
            self.cursor = self.items.first().map(Item::key);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Relee la tabla ya.
    pub(crate) fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.backoff = Duration::ZERO;
        if self.active {
            self.start_poll(cx);
        }
    }

    /// Alterna entre los puertos del proyecto y todos.
    pub(crate) fn toggle_all(&mut self, cx: &mut Context<'_, Self>) {
        self.set_scope(!self.show_all, cx);
    }

    /// Sin proyecto no hay filtro posible: se ven todos.
    fn showing_all(&self) -> bool {
        self.show_all || self.project.is_none()
    }

    /// Sigue al proyecto actual, a `[ports]` y a la visibilidad.
    fn sync(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let alive = |id: ProjectId| model.workspace.project(id).is_some();
        let project = model
            .workspace
            .current_project()
            .or(self.project.filter(|id| alive(*id)))
            .or_else(|| model.workspace.projects().first().map(|project| project.id));
        let enabled = model.config.ports.enabled;
        let active = enabled && model.dock_visible() && model.dock_panel() == DockPanel::Ports;
        let refresh = Duration::from_millis(model.config.ports.refresh_ms);
        let mut distros: Vec<String> = model
            .workspace
            .projects()
            .iter()
            .filter(|project| model.workspace.project_has_tabs(project.id))
            .filter_map(|project| project.host.wsl_distro().map(str::to_owned))
            .collect();
        distros.sort();
        distros.dedup();
        // Los de WSL, solo con pestañas: no se arranca una distro parada.
        let mut engines: Vec<Engine> = Vec::new();
        for project in model.workspace.projects() {
            let awake =
                project.host.wsl_distro().is_none() || model.workspace.project_has_tabs(project.id);
            if awake
                && let Some(engine) = model.container_engine(project.id)
                && !engines.contains(&engine)
            {
                engines.push(engine);
            }
        }

        if project != self.project {
            self.project = project;
            self.cursor = None;
            self.confirm = None;
            self.menu = None;
            self.filter.reset();
        }
        if enabled != self.enabled {
            self.enabled = enabled;
            if !enabled {
                self.entries.clear();
                self.wsl.clear();
                self.containers.clear();
                self.load = Load::Idle;
            }
        }
        if active != self.active
            || refresh != self.refresh
            || distros != self.distros
            || engines != self.engines
        {
            self.active = active;
            self.refresh = refresh;
            self.wsl.retain(|ports| distros.contains(&ports.distro));
            self.distros = distros;
            self.containers
                .retain(|(engine, _)| engines.contains(engine));
            self.engines = engines;
            if active {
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
        self.container_polls.clear();
    }

    /// (Re)arranca el sondeo: lee ya y luego cada `refresh` (o con espera
    /// creciente si la lectura falla).
    fn start_poll(&mut self, cx: &mut Context<'_, Self>) {
        #[cfg(feature = "studio")]
        if self.sample.is_some() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        if self.load == Load::Idle {
            self.load = Load::Loading;
        }
        let generation = self.generation;
        self.container_polls = self
            .engines
            .iter()
            .map(|engine| Self::poll_containers(generation, engine.clone(), cx))
            .collect();
        let distros = self.distros.clone();
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let distros = distros.clone();
                let reading: Reading = cx
                    .background_executor()
                    .spawn(async move {
                        let wsl = distros
                            .into_iter()
                            .map(|distro| {
                                let scan = axf_ports::wsl::list(&distro);
                                (distro, scan)
                            })
                            .collect();
                        (axf_ports::list(), wsl)
                    })
                    .await;
                let next = this.update(cx, |this, cx| this.apply_list(generation, reading, cx));
                let Ok(Some(next)) = next else {
                    break;
                };
                cx.background_executor().timer(next).await;
            }
        }));
        cx.notify();
    }

    /// Bucle de lectura de los contenedores de un engine. Si falla, espera
    /// cada vez más (sin Docker instalado no se insiste cada pocos segundos).
    fn poll_containers(generation: u64, engine: Engine, cx: &mut Context<'_, Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut backoff = Duration::ZERO;
            loop {
                let query = engine.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { inspect::list(&query) })
                    .await;
                let failed = result.is_err();
                let next = this.update(cx, |this, cx| {
                    this.apply_containers(generation, &engine, result, cx)
                });
                let Ok(Some(refresh)) = next else {
                    break;
                };
                backoff = if failed {
                    (backoff * 2).clamp(refresh, MAX_BACKOFF)
                } else {
                    Duration::ZERO
                };
                cx.background_executor().timer(backoff.max(refresh)).await;
            }
        })
    }

    /// Guarda los contenedores de un engine y devuelve cada cuánto releer
    /// (`None`: la lectura es de otra generación). Un timeout conserva los
    /// anteriores; con el engine parado no hay puertos publicados.
    fn apply_containers(
        &mut self,
        generation: u64,
        engine: &Engine,
        result: Result<Vec<Container>, CliError>,
        cx: &mut Context<'_, Self>,
    ) -> Option<Duration> {
        if generation != self.generation {
            return None;
        }
        match result {
            Ok(containers) => {
                self.model.update(cx, |model, cx| {
                    model.attribute_containers(engine, &containers, cx);
                });
                match self.containers.iter_mut().find(|(item, _)| item == engine) {
                    Some((_, list)) => *list = containers,
                    None => self.containers.push((engine.clone(), containers)),
                }
            }
            Err(CliError::Timeout) => {}
            Err(error) => {
                tracing::debug!("puertos de contenedores no disponibles: {error}");
                self.containers.retain(|(item, _)| item != engine);
            }
        }
        self.rebuild(cx);
        cx.notify();
        let refresh = self.model.read(cx).config.containers.refresh_ms;
        Some(Duration::from_millis(refresh))
    }

    /// Aplica una lectura y devuelve la espera hasta la siguiente (`None`
    /// detiene el bucle: la lectura es de otra generación).
    fn apply_list(
        &mut self,
        generation: u64,
        (result, wsl): Reading,
        cx: &mut Context<'_, Self>,
    ) -> Option<Duration> {
        if generation != self.generation {
            return None;
        }
        self.apply_wsl(wsl);
        let next = match result {
            Ok(listeners) => {
                self.load = Load::Ready;
                self.backoff = Duration::ZERO;
                self.entries = axf_ports::group(listeners);
                self.refresh
            }
            Err(error) => {
                if self.load != Load::Unavailable(error.clone()) {
                    tracing::info!("puertos no disponibles: {error}");
                }
                self.load = Load::Unavailable(error);
                self.entries.clear();
                self.backoff = (self.backoff * 2).clamp(self.refresh, MAX_BACKOFF);
                self.backoff
            }
        };
        self.rebuild(cx);
        cx.notify();
        Some(next)
    }

    /// Guarda las lecturas de WSL. Una distro que falla conserva su última
    /// lista (un fallo puntual no hace parpadear las filas) y se registra.
    fn apply_wsl(&mut self, wsl: Vec<(String, Result<WslScan, PortsError>)>) {
        for (distro, scan) in wsl {
            match scan {
                Ok(scan) => {
                    let ports = DistroPorts {
                        entries: axf_ports::group(scan.listeners),
                        processes: scan.processes,
                        distro,
                    };
                    match self.wsl.iter_mut().find(|item| item.distro == ports.distro) {
                        Some(item) => *item = ports,
                        None => self.wsl.push(ports),
                    }
                }
                Err(error) => tracing::debug!("puertos de WSL ({distro}) no disponibles: {error}"),
            }
        }
    }

    /// Recalcula proceso, pertenencia, filtro y filas.
    fn rebuild(&mut self, cx: &mut Context<'_, Self>) {
        self.collect_rows(cx);
        self.rebuild_items();
    }

    /// Todos los puertos con su proceso o contenedor y su proyecto.
    fn collect_rows(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let roots = model.container_roots();
        #[cfg(feature = "studio")]
        let mut rows = match &self.sample {
            Some(sample) => sample.clone(),
            None => self.socket_rows(model, &roots),
        };
        #[cfg(not(feature = "studio"))]
        let mut rows = self.socket_rows(model, &roots);
        let readings = self
            .containers
            .iter()
            .map(|(engine, containers)| (engine, containers.as_slice()));
        let published = published::collect(readings, |container| {
            ownership::resolve(container, &roots, model.container_owner(&container.id))
                .map(|(project, _)| project)
        });
        published::merge(&mut rows, published);
        for row in &mut rows {
            let Some(owner) = row.owner else { continue };
            row.project_name = model
                .workspace
                .project(owner.project)
                .map(|project| project.name.to_string());
            row.tab_title = owner
                .tab
                .and_then(|tab| model.workspace.tab(tab))
                .map(|tab| tab.title.clone());
        }
        rows.sort_by_key(|row| (row.entry.port, row.key()));
        self.rows = rows;
    }

    /// Sockets en escucha de Windows y de las distros.
    fn socket_rows(&self, model: &AppModel, roots: &[Root<ProjectId>]) -> Vec<PortRow> {
        let show_system = model.config.ports.show_system;
        // Puertos que ya se ven desde su distro: su relé de Windows sobra.
        let wsl_ports: HashSet<u16> = self
            .wsl
            .iter()
            .flat_map(|ports| ports.entries.iter().map(|entry| entry.port))
            .collect();
        let mut rows: Vec<PortRow> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let pid = entry.pid;
                let name = model
                    .process_name(pid)
                    .map_or_else(|| format!("PID {pid}"), str::to_owned);
                let relay = system::relay(&name);
                if relay == Some("WSL") && wsl_ports.contains(&entry.port) {
                    return None;
                }
                let owner = model.port_owner(pid, roots);
                let visible = show_system || owner.is_some() || !system::is_system(pid, &name);
                visible.then(|| PortRow {
                    entry: entry.clone(),
                    relay,
                    name,
                    owner,
                    distro: None,
                    container: None,
                    tab_title: None,
                    project_name: None,
                })
            })
            .collect();
        for ports in &self.wsl {
            // Solo las raíces de esa distro: otra puede tener la misma ruta.
            let distro_roots: Vec<Root<ProjectId>> = model
                .workspace
                .projects()
                .iter()
                .filter(|project| project.host.wsl_distro() == Some(ports.distro.as_str()))
                .map(|project| Root::new(project.id, &project.root.to_string_lossy()))
                .collect();
            rows.extend(ports.entries.iter().map(|entry| {
                let process = ports.processes.get(&entry.pid);
                let owner = process
                    .and_then(|process| process.cwd.as_deref())
                    .and_then(|cwd| owner_of_path(cwd, &distro_roots))
                    .map(|project| PortOwner { project, tab: None });
                let name = process
                    .map(|process| process.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("PID {}", entry.pid));
                PortRow {
                    entry: entry.clone(),
                    // `docker-proxy` dentro de la distro.
                    relay: system::relay(&name),
                    name,
                    owner,
                    distro: Some(ports.distro.clone()),
                    container: None,
                    tab_title: None,
                    project_name: None,
                }
            }));
        }
        rows
    }

    /// Aplica alcance, filtro y grupos plegados.
    fn rebuild_items(&mut self) {
        let query = self.filter.query();
        let is_own = |row: &PortRow| {
            row.owner
                .is_some_and(|owner| Some(owner.project) == self.project)
        };
        let found: Vec<&PortRow> = self.rows.iter().filter(|row| row.matches(query)).collect();
        self.scope = Scope {
            all: self.showing_all(),
            own: found.iter().filter(|row| is_own(row)).count(),
            total: found.len(),
        };
        let flat = |rows: Vec<PortRow>| -> Vec<Item> {
            rows.into_iter()
                .map(|row| Item::Port(Box::new(row)))
                .collect()
        };
        self.items = match self.project {
            // Filtrando se ve todo desplegado.
            Some(project) if self.show_all => {
                let none = HashSet::new();
                let collapsed = if query.is_empty() {
                    &self.collapsed
                } else {
                    &none
                };
                grouped(found.into_iter().cloned().collect(), project, collapsed)
            }
            Some(_) => flat(
                found
                    .into_iter()
                    .filter(|row| is_own(row))
                    .cloned()
                    .collect(),
            ),
            None => flat(found.into_iter().cloned().collect()),
        };
        // El cursor sobrevive si su fila sigue visible.
        if let Some(cursor) = &self.cursor
            && !self.items.iter().any(|item| &item.key() == cursor)
        {
            self.cursor = None;
        }
    }

    fn cursor_index(&self) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        self.items.iter().position(|item| item.key() == cursor)
    }

    fn cursor_row(&self) -> Option<PortRow> {
        match self.items.get(self.cursor_index()?)? {
            Item::Port(row) => Some((**row).clone()),
            Item::Group { .. } => None,
        }
    }

    fn select(&mut self, key: String, cx: &mut Context<'_, Self>) {
        self.cursor = Some(key);
        cx.notify();
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() - 1;
        let next = match (self.cursor_index(), delta) {
            (_, isize::MIN) => 0,
            (_, isize::MAX) => last,
            (Some(index), delta) => (index as isize + delta).clamp(0, last as isize) as usize,
            (None, _) => 0,
        };
        self.cursor = Some(self.items[next].key());
        self.scroll.scroll_to_item(next);
        cx.notify();
    }

    fn cursor_group(&self) -> Option<(Group, bool)> {
        match self.items.get(self.cursor_index()?)? {
            Item::Group {
                group, expanded, ..
            } => Some((*group, *expanded)),
            Item::Port(_) => None,
        }
    }

    /// Pliega o despliega un grupo (filtrando, todos están desplegados).
    fn set_collapsed(&mut self, group: Group, collapsed: bool, cx: &mut Context<'_, Self>) {
        if !self.filter.query().is_empty() {
            return;
        }
        if collapsed {
            self.collapsed.insert(group);
        } else {
            self.collapsed.remove(&group);
        }
        self.hovered = None;
        self.rebuild_items();
        cx.notify();
    }

    /// ←: pliega el grupo o sube a él desde un puerto.
    fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        match self.cursor_group() {
            Some((group, true)) => self.set_collapsed(group, true, cx),
            Some(_) => {}
            None => {
                let parent = self.cursor_index().and_then(|index| {
                    self.items[..index]
                        .iter()
                        .rev()
                        .find(|item| matches!(item, Item::Group { .. }))
                        .map(Item::key)
                });
                if let Some(parent) = parent {
                    self.select(parent, cx);
                }
            }
        }
    }

    /// →: despliega el grupo o baja a su primer puerto.
    fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        match self.cursor_group() {
            Some((_, true)) => self.move_cursor(1, cx),
            Some((group, false)) => self.set_collapsed(group, false, cx),
            None => {}
        }
    }

    /// Enter: abre el puerto en el navegador. Con una confirmación abierta,
    /// la acepta.
    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.accept_confirm(cx);
            return;
        }
        if let Some((group, expanded)) = self.cursor_group() {
            self.set_collapsed(group, expanded, cx);
            return;
        }
        self.run_on_cursor(RowAction::Open, window, cx);
    }

    /// Acción de teclado sobre la fila seleccionada.
    fn run_on_cursor(
        &mut self,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(row) = self.cursor_row() {
            self.run(row, action, window, cx);
        }
    }

    /// Esc: cierra la confirmación o devuelve el foco a la terminal.
    fn escape(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        } else {
            cx.emit(PortsEvent::Dismiss);
        }
    }
}

impl FilterHost for PortsView {
    const ID: &'static str = "ports";
    const PLACEHOLDER: &'static str = "Filtrar puertos…";

    fn filter(&self) -> &ListFilter {
        &self.filter
    }

    fn filter_mut(&mut self) -> &mut ListFilter {
        &mut self.filter
    }

    fn filter_changed(&mut self, _: &mut Context<'_, Self>) {
        self.hovered = None;
        self.rebuild_items();
    }

    fn focus_rows(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_list(window, cx);
    }

    fn set_scope(&mut self, all: bool, cx: &mut Context<'_, Self>) {
        self.show_all = all;
        self.hovered = None;
        self.rebuild_items();
        cx.notify();
    }
}
