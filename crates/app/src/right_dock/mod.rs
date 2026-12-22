//! Panel derecho: la vista de la sección activa y, pegado al borde de la
//! ventana, un raíl de iconos siempre visible (`rail`) con el toggle del
//! panel, una entrada por sección de [`DockPanel`] y los ajustes al pie.
//! Cerrado, solo queda el raíl. Pulsar la sección activa cierra el panel;
//! otra, la muestra. La sección, la visibilidad y el orden del raíl
//! (`reorder`) se guardan en la sesión, igual que el ancho, que se cambia
//! arrastrando el borde izquierdo de la tarjeta (doble clic: por defecto).
//! `header` es la cabecera común de las secciones, `filter` el filtro y el
//! alcance de las que listan (Contenedores y Puertos) y `parts` las piezas
//! que comparten sus filas.

pub(crate) mod filter;
pub(crate) mod header;
pub(crate) mod parts;
mod rail;
mod reorder;

pub(crate) use reorder::normalize_order;

use axf_ui::components::SurfaceExt as _;
use axf_ui::gpui::AnyElement;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AppContext as _, ClickEvent, Context, DragMoveEvent, Entity, EventEmitter,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};
use axf_workspace::{ProjectId, TabId};

use crate::containers::{ContainersEvent, ContainersView};
use crate::explorer::{ExplorerEvent, ExplorerView};
use crate::git::{CommitWizard, GitEvent, GitView};
use crate::model::AppModel;
use crate::panes::drag::DragGhost;
use crate::ports::{PortsEvent, PortsView};

/// Estado de una sección del dock en un proyecto SSH: sus archivos, git,
/// contenedores y puertos viven en otra máquina y aún no hay adaptador
/// remoto. La terminal sí funciona.
pub(crate) fn ssh_unavailable(icon: &'static str) -> axf_ui::gpui::AnyElement {
    axf_ui::components::EmptyState::new(
        icon,
        "No disponible en proyectos SSH",
        "Esta sección aún no lee máquinas remotas; usa la terminal del proyecto.",
    )
    .ring()
    .into_any_element()
}

/// `true` si el proyecto que sigue una sección del dock es SSH.
pub(crate) fn is_ssh(model: &AppModel, project: Option<ProjectId>) -> bool {
    project.is_some_and(|project| model.is_ssh_project(project))
}

/// Ancho del panel en la base de 14 px (se escala con la fuente).
const PANEL_BASE_WIDTH: f32 = 280.0;
/// Ancho mínimo del panel, en unidades de fuente.
const PANEL_MIN_UNITS: f32 = 16.0;
/// Fracción máxima de la ventana que ocupa el panel.
const PANEL_MAX_FRACTION: f32 = 0.35;

/// Ancho del contenido del panel (sin el raíl) con el valor guardado.
fn dock_width(metrics: UiMetrics, window: &Window, stored: Option<u16>) -> Pixels {
    let base = stored.map_or(PANEL_BASE_WIDTH, f32::from);
    metrics
        .sidebar_width(base)
        .min(window.viewport_size().width * PANEL_MAX_FRACTION)
        .max(metrics.font_size * PANEL_MIN_UNITS)
}

/// `true` si la ventana deja elegir ancho: en una estrecha, el máximo no
/// llega al mínimo y el panel mide siempre lo mismo.
fn can_resize(metrics: UiMetrics, viewport: Pixels) -> bool {
    viewport * PANEL_MAX_FRACTION > metrics.font_size * PANEL_MIN_UNITS
}

/// Ancho en píxeles → valor guardado (base de 14 px).
fn stored_width(metrics: UiMetrics, width: Pixels) -> u16 {
    let unit = f32::from(metrics.font_size).max(1.0);
    (f32::from(width) * 14.0 / unit)
        .round()
        .clamp(0.0, f32::from(u16::MAX)) as u16
}

/// Arrastre del borde izquierdo de la tarjeta.
#[derive(Clone, Copy, Debug)]
struct DockResize;

/// Inicio de un arrastre de ancho: posición del puntero y ancho.
#[derive(Clone, Copy, Debug)]
struct ResizeStart {
    x: Pixels,
    width: Pixels,
}

/// Secciones del panel derecho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DockPanel {
    /// Explorador de archivos del proyecto actual.
    Explorer,
    /// Contenedores del proyecto actual.
    Containers,
    /// Puertos en escucha del proyecto actual (o de todo el sistema).
    Ports,
    /// Cambios git del proyecto actual.
    Git,
}

/// `(vista, id en sesión, icono, etiqueta, id de acción para el atajo)`.
const PANELS: &[(DockPanel, &str, &str, &str, &str)] = &[
    (
        DockPanel::Explorer,
        "explorer",
        icons::FILE_TREE,
        "Explorador de archivos",
        "explorer.focus",
    ),
    (
        DockPanel::Containers,
        "containers",
        icons::CONTAINER,
        "Contenedores",
        "containers.focus",
    ),
    (
        DockPanel::Ports,
        "ports",
        icons::PLUG_CONNECTED,
        "Puertos",
        "ports.focus",
    ),
    (DockPanel::Git, "git", icons::GIT_BRANCH, "Git", "git.focus"),
];

impl DockPanel {
    fn entry(
        self,
    ) -> &'static (
        DockPanel,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ) {
        PANELS
            .iter()
            .find(|entry| entry.0 == self)
            .unwrap_or(&PANELS[0])
    }

    /// Id estable en la sesión.
    pub(crate) fn id(self) -> &'static str {
        self.entry().1
    }

    /// Vista por id de sesión.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        PANELS
            .iter()
            .find(|entry| entry.1 == id)
            .map(|entry| entry.0)
    }
}

/// Eventos hacia la ventana.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RightDockEvent {
    /// La vista suelta el foco: volver a la terminal.
    Dismiss,
    /// Abrir el asistente de commit en un modal.
    OpenCommit(Entity<CommitWizard>),
}

/// Vista del panel derecho.
pub(crate) struct RightDockView {
    model: Entity<AppModel>,
    explorer: Entity<ExplorerView>,
    containers: Entity<ContainersView>,
    ports: Entity<PortsView>,
    git: Entity<GitView>,
    /// Destino de la sección del raíl que se arrastra.
    rail_drop: Option<reorder::RailDrop>,
    /// Dónde se pulsó el asa de ancho.
    resize: Option<ResizeStart>,
    /// El asa se está arrastrando (y se resalta).
    resizing: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RightDockView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RightDockView").finish_non_exhaustive()
    }
}

impl EventEmitter<RightDockEvent> for RightDockView {}

impl RightDockView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        let explorer = cx.new(|cx| ExplorerView::new(model.clone(), cx));
        let containers = cx.new(|cx| ContainersView::new(model.clone(), cx));
        let ports = cx.new(|cx| PortsView::new(model.clone(), cx));
        let git = cx.new(|cx| GitView::new(model.clone(), cx));
        let subscriptions = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            // El aviso de contenedores caídos del raíl.
            cx.observe(&containers, |_, _, cx| cx.notify()),
            cx.subscribe(&explorer, |_, _, event, cx| match event {
                ExplorerEvent::Dismiss => cx.emit(RightDockEvent::Dismiss),
            }),
            cx.subscribe(&containers, |_, _, event, cx| match event {
                ContainersEvent::Dismiss => cx.emit(RightDockEvent::Dismiss),
            }),
            cx.subscribe(&ports, |_, _, event, cx| match event {
                PortsEvent::Dismiss => cx.emit(RightDockEvent::Dismiss),
            }),
            cx.subscribe(&git, |_, _, event, cx| match event {
                GitEvent::Dismiss => cx.emit(RightDockEvent::Dismiss),
                GitEvent::OpenCommit(wizard) => {
                    cx.emit(RightDockEvent::OpenCommit(wizard.clone()));
                }
            }),
        ];
        Self {
            model,
            explorer,
            containers,
            ports,
            git,
            rail_drop: None,
            resize: None,
            resizing: false,
            _subscriptions: subscriptions,
        }
    }

    /// Abre la sección de contenedores y le da el foco de teclado.
    pub(crate) fn focus_containers(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Containers, cx);
        self.containers
            .update(cx, |containers, cx| containers.focus_list(window, cx));
    }

    /// Relee la lista de contenedores.
    pub(crate) fn refresh_containers(&mut self, cx: &mut Context<'_, Self>) {
        self.containers
            .update(cx, |containers, cx| containers.refresh(cx));
    }

    /// Alterna entre los contenedores del proyecto y todos.
    pub(crate) fn toggle_all_containers(&mut self, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Containers, cx);
        self.containers
            .update(cx, |containers, cx| containers.toggle_all(cx));
    }

    /// `compose up -d` del proyecto actual.
    pub(crate) fn compose_up(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.containers
            .update(cx, |containers, cx| containers.compose_up(window, cx));
    }

    /// Pide confirmación para `compose down` del proyecto actual (en la
    /// sección de contenedores, que se abre).
    pub(crate) fn compose_down(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_containers(window, cx);
        self.containers
            .update(cx, |containers, cx| containers.request_compose_down(cx));
    }

    /// Abre la sección de puertos y le da el foco de teclado.
    pub(crate) fn focus_ports(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Ports, cx);
        self.ports
            .update(cx, |ports, cx| ports.focus_list(window, cx));
    }

    /// Relee la tabla de puertos.
    pub(crate) fn refresh_ports(&mut self, cx: &mut Context<'_, Self>) {
        self.ports.update(cx, |ports, cx| ports.refresh(cx));
    }

    /// Alterna entre los puertos del proyecto y todos.
    pub(crate) fn toggle_all_ports(&mut self, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Ports, cx);
        self.ports.update(cx, |ports, cx| ports.toggle_all(cx));
    }

    /// Abre la sección Git y le da el foco de teclado.
    pub(crate) fn focus_git(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Git, cx);
        self.git.update(cx, |git, cx| git.focus_list(window, cx));
    }

    /// Relee el estado git del proyecto actual.
    pub(crate) fn refresh_git(&mut self, cx: &mut Context<'_, Self>) {
        self.git.update(cx, |git, cx| git.refresh(cx));
    }

    /// `git add -A` del proyecto actual.
    pub(crate) fn git_stage_all(&mut self, cx: &mut Context<'_, Self>) {
        self.git.update(cx, |git, cx| git.stage_all(cx));
    }

    /// Abre Git y enfoca el mensaje; si ya tiene texto, confirma.
    pub(crate) fn git_commit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let visible = {
            let model = self.model.read(cx);
            model.dock_visible() && model.dock_panel() == DockPanel::Git
        };
        self.show(DockPanel::Git, cx);
        self.git.update(cx, |git, cx| {
            if visible && git.has_message(cx) {
                git.commit(window, cx);
            } else {
                git.focus_commit(window, cx);
            }
        });
    }

    /// Diff del archivo seleccionado en Git.
    pub(crate) fn git_open_diff(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.git.update(cx, |git, cx| git.open_diff(window, cx));
    }

    /// `git push|pull|fetch` del proyecto actual en una pestaña.
    pub(crate) fn git_remote(
        &mut self,
        remote: axf_git::Remote,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.git
            .update(cx, |git, cx| git.remote(remote, window, cx));
    }

    /// Alterna la vista de archivos de Git entre lista y árbol.
    pub(crate) fn git_toggle_tree(&mut self, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Git, cx);
        self.git.update(cx, |git, cx| git.toggle_tree(cx));
    }

    /// Abre Git con el grafo desplegado y le da el foco de teclado.
    pub(crate) fn focus_git_graph(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Git, cx);
        self.git.update(cx, |git, cx| git.focus_graph(window, cx));
    }

    /// Alterna el grafo de Git entre todas las ramas y la actual.
    pub(crate) fn git_toggle_graph_scope(&mut self, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Git, cx);
        self.git.update(cx, |git, cx| git.toggle_graph_scope(cx));
    }

    /// Sincroniza la rama actual con el remoto, en segundo plano.
    pub(crate) fn git_sync(&mut self, cx: &mut Context<'_, Self>) {
        self.git.update(cx, |git, cx| git.sync_remote(cx));
    }

    /// Abre Git con el selector de ramas; `create` lo abre listo para
    /// escribir el nombre de una rama nueva.
    pub(crate) fn git_branches(
        &mut self,
        create: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.show(DockPanel::Git, cx);
        self.git
            .update(cx, |git, cx| git.open_branches(create, window, cx));
    }

    /// Abre Git filtrado a lo que tocó el agente de `tab`.
    pub(crate) fn show_agent_changes(
        &mut self,
        tab: TabId,
        label: String,
        cx: &mut Context<'_, Self>,
    ) {
        self.show(DockPanel::Git, cx);
        self.git
            .update(cx, |git, cx| git.show_agent(tab, label, cx));
    }

    /// Abre el panel (si estaba cerrado) en la sección `panel`.
    pub(crate) fn show(&mut self, panel: DockPanel, cx: &mut Context<'_, Self>) {
        self.model.update(cx, |model, cx| {
            model.set_dock_panel(panel, cx);
            model.set_dock_visible(true, cx);
        });
    }

    /// Abre o cierra el panel. Al cerrarse, el foco vuelve a la terminal (la
    /// vista desaparece).
    pub(crate) fn toggle(&mut self, cx: &mut Context<'_, Self>) {
        let visible = self.model.read(cx).dock_visible();
        self.model
            .update(cx, |model, cx| model.set_dock_visible(!visible, cx));
        if visible {
            cx.emit(RightDockEvent::Dismiss);
        }
    }

    /// Abre el explorador y le da el foco de teclado.
    pub(crate) fn focus_explorer(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Explorer, cx);
        self.explorer
            .update(cx, |explorer, cx| explorer.focus_tree(window, cx));
    }

    /// Relee las carpetas del explorador.
    pub(crate) fn refresh_explorer(&mut self, cx: &mut Context<'_, Self>) {
        self.explorer
            .update(cx, |explorer, cx| explorer.refresh(cx));
    }

    /// Abre el explorador desplegado hasta `rel` (cwd de la terminal).
    pub(crate) fn reveal(&mut self, project: ProjectId, rel: &str, cx: &mut Context<'_, Self>) {
        self.show(DockPanel::Explorer, cx);
        self.explorer
            .update(cx, |explorer, cx| explorer.reveal(project, rel, cx));
    }

    /// Asa de ancho pegada al borde izquierdo de la tarjeta.
    fn render_resize_handle(&self, width: Pixels, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let dragging = self.resizing;
        let hit = metrics.splitter_hit() * 2.0;
        div()
            .id("dock-resize")
            .group("dock-resize")
            .absolute()
            .top(metrics.spacing_lg())
            .bottom(metrics.spacing_lg())
            .left(-hit / 2.0)
            .w(hit)
            .flex()
            .justify_center()
            .cursor_col_resize()
            .child(
                div()
                    .h_full()
                    .w(metrics.splitter())
                    .rounded(metrics.radius_full())
                    .when(dragging, |this| this.bg(ui.accent))
                    .group_hover("dock-resize", |this| this.bg(ui.accent_muted)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.resize = Some(ResizeStart {
                        x: event.position.x,
                        width,
                    });
                    cx.stop_propagation();
                }),
            )
            .on_drag(DockResize, |_, _, _, cx| cx.new(|_| DragGhost::empty()))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DockResize>, window, cx| {
                    this.drag_width(event.event.position.x, window, cx);
                }),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                this.resize = None;
                if event.click_count() == 2 {
                    this.model
                        .update(cx, |model, cx| model.set_dock_width(None, cx));
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// Ancho nuevo con el puntero en `x`: el panel crece hacia la izquierda.
    fn drag_width(&mut self, x: Pixels, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(start) = self.resize else {
            return;
        };
        self.resizing = true;
        let metrics = theme::metrics(cx);
        let wanted = start.width + (start.x - x);
        let width = wanted
            .min(window.viewport_size().width * PANEL_MAX_FRACTION)
            .max(metrics.font_size * PANEL_MIN_UNITS);
        let stored = stored_width(metrics, width);
        self.model
            .update(cx, |model, cx| model.set_dock_width(Some(stored), cx));
    }

    /// Studio: abre el explorador y le aplica `f`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_explorer(
        &mut self,
        f: impl FnOnce(&mut ExplorerView, &mut Window, &mut Context<'_, ExplorerView>),
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus_explorer(window, cx);
        self.explorer
            .update(cx, |explorer, cx| f(explorer, window, cx));
    }

    /// Studio: abre Git en `state`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_git(
        &mut self,
        state: crate::git::StudioGit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus_git(window, cx);
        self.git
            .update(cx, |git, cx| git.studio_show(state, window, cx));
    }

    /// Studio: abre Contenedores en `state`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_containers(
        &mut self,
        state: crate::containers::StudioContainers,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus_containers(window, cx);
        self.containers
            .update(cx, |view, cx| view.studio_show(state, window, cx));
    }

    /// Studio: abre Puertos en `state`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_ports(
        &mut self,
        state: crate::ports::StudioPorts,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus_ports(window, cx);
        self.ports
            .update(cx, |view, cx| view.studio_show(state, window, cx));
    }

    /// Clic en una sección del raíl: la activa con el panel abierto la
    /// cierra; cualquier otra la muestra (abriendo el panel si hace falta).
    fn rail_select(&mut self, panel: DockPanel, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        if model.dock_visible() && model.dock_panel() == panel {
            self.toggle(cx);
        } else {
            self.show(panel, cx);
        }
    }
}

impl Render for RightDockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let model = self.model.read(cx);
        let active = model.dock_visible().then(|| model.dock_panel());
        let width = dock_width(metrics, window, model.dock_width());
        self.resizing &= cx.has_active_drag();
        let handle = active
            .filter(|_| can_resize(metrics, window.viewport_size().width))
            .map(|_| self.render_resize_handle(width, cx));
        let view = active.map(|panel| match panel {
            DockPanel::Explorer => self.explorer.clone().into_any_element(),
            DockPanel::Containers => self.containers.clone().into_any_element(),
            DockPanel::Ports => self.ports.clone().into_any_element(),
            DockPanel::Git => self.git.clone().into_any_element(),
        });
        // La vista activa es una tarjeta como los paneles; el raíl queda
        // sobre el chrome, pegado al borde de la ventana.
        div()
            .flex()
            .flex_shrink_0()
            .h_full()
            .when_some(view, |this, view| {
                this.child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .h_full()
                        .w(width)
                        .child(
                            div()
                                .size_full()
                                .overflow_hidden()
                                .side_surface(ui, metrics)
                                .child(view),
                        )
                        .children(handle),
                )
            })
            .child(self.render_rail(active, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_ui::gpui::px;

    #[test]
    fn a_narrow_window_has_a_single_width() {
        let metrics = UiMetrics::new(px(14.0));
        assert!(can_resize(metrics, px(1280.0)));
        // 640 × 0.35 = 224 = 14 × 16.
        assert!(!can_resize(metrics, px(640.0)));
        assert!(!can_resize(UiMetrics::new(px(20.0)), px(900.0)));
    }
}
