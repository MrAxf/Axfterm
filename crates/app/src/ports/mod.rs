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
//! - `actions`: qué hace cada acción sobre un puerto.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `render`: cabecera, confirmación, filas y estados vacíos.

mod actions;
mod menu;
mod render;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use axf_containers::ownership::{Root, owner_of_path};
use axf_ports::wsl::{WslProcess, WslScan};
use axf_ports::{Listener, PortEntry, PortsError, system};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, Point, ScrollStrategy,
    Subscription, Task, UniformListScrollHandle, Window,
};
use axf_workspace::ProjectId;

use crate::model::{AppModel, PortOwner};
use crate::right_dock::DockPanel;

pub(crate) use actions::RowAction;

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

/// Un puerto visible con lo que se sabe de su proceso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PortRow {
    pub(crate) entry: PortEntry,
    /// Ejecutable del proceso dueño (o `pid N` si el escaneo aún no lo vio).
    pub(crate) name: String,
    pub(crate) owner: Option<PortOwner>,
    /// `WSL`, `Docker`…: el proceso solo reenvía el puerto.
    pub(crate) relay: Option<&'static str>,
    /// Distro WSL en la que escucha (el pid es de Linux).
    pub(crate) distro: Option<String>,
}

impl PortRow {
    /// Clave estable de la fila: `pid:puerto`, con la distro delante si es
    /// de WSL (los pids de Linux y de Windows pueden coincidir).
    pub(crate) fn key(&self) -> String {
        match &self.distro {
            Some(distro) => format!("wsl/{distro}/{}", self.entry.key()),
            None => self.entry.key(),
        }
    }

    /// `:3000 · node.exe`, para avisos y confirmaciones.
    fn label(&self) -> String {
        format!(":{} · {}", self.entry.port, self.name)
    }

    /// Se puede cerrar desde aquí: ni pid reservado ni relé.
    pub(crate) fn killable(&self) -> bool {
        self.relay.is_none()
            && match self.distro {
                Some(_) => self.entry.pid > 1,
                None => !system::is_reserved_pid(self.entry.pid),
            }
    }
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
    scroll: UniformListScrollHandle,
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
    /// Puertos visibles (del proyecto o todos).
    rows: Vec<PortRow>,
    /// Clave de la fila seleccionada (`pid:puerto`).
    cursor: Option<String>,
    show_all: bool,
    /// Invalida las lecturas en curso al ocultarse o refrescar.
    generation: u64,
    poll: Option<Task<()>>,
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
            scroll: UniformListScrollHandle::new(),
            project: None,
            enabled: false,
            active: false,
            refresh: Duration::from_secs(3),
            load: Load::Idle,
            entries: Vec::new(),
            distros: Vec::new(),
            wsl: Vec::new(),
            rows: Vec::new(),
            cursor: None,
            show_all: false,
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
            self.cursor = self.rows.first().map(PortRow::key);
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
        self.show_all = !self.show_all;
        self.rebuild(cx);
        cx.notify();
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

        if project != self.project {
            self.project = project;
            self.cursor = None;
            self.confirm = None;
            self.menu = None;
        }
        if enabled != self.enabled {
            self.enabled = enabled;
            if !enabled {
                self.entries.clear();
                self.wsl.clear();
                self.load = Load::Idle;
            }
        }
        if active != self.active || refresh != self.refresh || distros != self.distros {
            self.active = active;
            self.refresh = refresh;
            self.wsl.retain(|ports| distros.contains(&ports.distro));
            self.distros = distros;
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
    }

    /// (Re)arranca el sondeo: lee ya y luego cada `refresh` (o con espera
    /// creciente si la lectura falla).
    fn start_poll(&mut self, cx: &mut Context<'_, Self>) {
        self.generation = self.generation.wrapping_add(1);
        if self.load == Load::Idle {
            self.load = Load::Loading;
        }
        let generation = self.generation;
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
        let model = self.model.read(cx);
        let roots = model.container_roots();
        let show_all = self.showing_all();
        let show_system = model.config.ports.show_system;
        let visible_owner = |owner: Option<PortOwner>| {
            owner.is_some_and(|owner| Some(owner.project) == self.project)
        };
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
                let owner = model.port_owner(pid, &roots);
                let visible = if show_all {
                    show_system || owner.is_some() || !system::is_system(pid, &name)
                } else {
                    visible_owner(owner)
                };
                visible.then(|| PortRow {
                    entry: entry.clone(),
                    relay,
                    name,
                    owner,
                    distro: None,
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
            rows.extend(ports.entries.iter().filter_map(|entry| {
                let process = ports.processes.get(&entry.pid);
                let owner = process
                    .and_then(|process| process.cwd.as_deref())
                    .and_then(|cwd| owner_of_path(cwd, &distro_roots))
                    .map(|project| PortOwner { project, tab: None });
                (show_all || visible_owner(owner)).then(|| PortRow {
                    entry: entry.clone(),
                    name: process
                        .map(|process| process.name.clone())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| format!("PID {}", entry.pid)),
                    owner,
                    relay: None,
                    distro: Some(ports.distro.clone()),
                })
            }));
        }
        rows.sort_by_key(|row| (row.entry.port, row.key()));
        self.rows = rows;
        // El cursor sobrevive si su fila sigue visible.
        if let Some(cursor) = &self.cursor
            && !self.rows.iter().any(|row| &row.key() == cursor)
        {
            self.cursor = None;
        }
    }

    fn cursor_index(&self) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        self.rows.iter().position(|row| row.key() == cursor)
    }

    fn cursor_row(&self) -> Option<PortRow> {
        self.cursor_index().map(|index| self.rows[index].clone())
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
        let next = match (self.cursor_index(), delta) {
            (_, isize::MIN) => 0,
            (_, isize::MAX) => last,
            (Some(index), delta) => (index as isize + delta).clamp(0, last as isize) as usize,
            (None, _) => 0,
        };
        self.cursor = Some(self.rows[next].key());
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        cx.notify();
    }

    /// Enter: abre el puerto en el navegador. Con una confirmación abierta,
    /// la acepta.
    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.accept_confirm(cx);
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
