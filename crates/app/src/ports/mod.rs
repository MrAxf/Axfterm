//! Puertos TCP en escucha (sección del panel derecho).
//!
//! Sigue al proyecto de la pestaña enfocada, como el explorador. Mientras la
//! sección está a la vista relee la tabla de sockets del sistema en segundo
//! plano. Un puerto pertenece al proyecto si su proceso desciende de una de
//! sus terminales o trabaja en su carpeta; «todos» muestra los del sistema
//! entero (sin los procesos del sistema, salvo `ports.show_system`).
//!
//! - `actions`: qué hace cada acción sobre un puerto.
//! - `menu`: menú contextual (clic derecho y teclado).
//! - `render`: cabecera, confirmación, filas y estados vacíos.

mod actions;
mod menu;
mod render;

use std::collections::HashSet;
use std::time::Duration;

use axf_ports::{PortEntry, PortsError, system};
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
}

impl PortRow {
    /// `:3000 · node.exe`, para avisos y confirmaciones.
    fn label(&self) -> String {
        format!(":{} · {}", self.entry.port, self.name)
    }

    /// Se puede cerrar desde aquí: ni pid reservado ni relé.
    pub(crate) fn killable(&self) -> bool {
        self.relay.is_none() && !system::is_reserved_pid(self.entry.pid)
    }
}

/// Acción destructiva pendiente de confirmar en la propia sección.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirm {
    /// Cerrar el proceso dueño de un puerto (y sus descendientes).
    Kill {
        key: String,
        pid: u32,
        label: String,
    },
}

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
    /// Todos los puertos de la última lectura.
    entries: Vec<PortEntry>,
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
            self.cursor = self.rows.first().map(|row| row.entry.key());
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
                self.load = Load::Idle;
            }
        }
        if active != self.active || refresh != self.refresh {
            self.active = active;
            self.refresh = refresh;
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
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let result = cx
                    .background_executor()
                    .spawn(async move { axf_ports::list() })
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
        result: Result<Vec<axf_ports::Listener>, PortsError>,
        cx: &mut Context<'_, Self>,
    ) -> Option<Duration> {
        if generation != self.generation {
            return None;
        }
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

    /// Recalcula proceso, pertenencia, filtro y filas.
    fn rebuild(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let roots = model.container_roots();
        let show_all = self.showing_all();
        let show_system = model.config.ports.show_system;
        self.rows = self
            .entries
            .iter()
            .filter_map(|entry| {
                let pid = entry.pid;
                let name = model
                    .process_name(pid)
                    .map_or_else(|| format!("pid {pid}"), str::to_owned);
                let owner = model.port_owner(pid, &roots);
                let visible = if show_all {
                    show_system || owner.is_some() || !system::is_system(pid, &name)
                } else {
                    owner.is_some_and(|owner| Some(owner.project) == self.project)
                };
                visible.then(|| PortRow {
                    entry: entry.clone(),
                    relay: system::relay(&name),
                    name,
                    owner,
                })
            })
            .collect();
        // El cursor sobrevive si su fila sigue visible.
        if let Some(cursor) = &self.cursor
            && !self.rows.iter().any(|row| &row.entry.key() == cursor)
        {
            self.cursor = None;
        }
    }

    fn cursor_index(&self) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        self.rows.iter().position(|row| row.entry.key() == cursor)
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
        self.cursor = Some(self.rows[next].entry.key());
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
