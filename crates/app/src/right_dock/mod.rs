//! Panel derecho: la vista de la sección activa y, pegado al borde de la
//! ventana, un raíl de iconos siempre visible (`rail`) con el toggle del
//! panel, una entrada por sección de [`DockPanel`] y los ajustes al pie.
//! Cerrado, solo queda el raíl. Pulsar la sección activa cierra el panel;
//! otra, la muestra. La sección, la visibilidad y el orden del raíl
//! (`reorder`) se guardan en la sesión.

mod rail;
mod reorder;

pub(crate) use reorder::normalize_order;

use axf_ui::components::SurfaceExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Pixels,
    Render, Styled as _, Subscription, Window, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use crate::containers::{ContainersEvent, ContainersView};
use crate::explorer::{ExplorerEvent, ExplorerView};
use crate::git::{CommitWizard, GitEvent, GitView};
use crate::model::AppModel;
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
    .compact()
    .into_any_element()
}

/// `true` si el proyecto que sigue una sección del dock es SSH.
pub(crate) fn is_ssh(model: &AppModel, project: Option<ProjectId>) -> bool {
    project.is_some_and(|project| model.is_ssh_project(project))
}

/// Ancho del panel en la base de 14 px (se escala con la fuente).
const PANEL_BASE_WIDTH: f32 = 280.0;

/// Ancho del contenido del panel (sin el raíl).
fn dock_width(metrics: UiMetrics, window: &Window) -> Pixels {
    metrics
        .sidebar_width(PANEL_BASE_WIDTH)
        .min(window.viewport_size().width * 0.35)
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

    /// Abre Git filtrado a las rutas que tocó un agente.
    pub(crate) fn show_git_filtered(
        &mut self,
        project: ProjectId,
        paths: std::collections::BTreeSet<String>,
        label: String,
        cx: &mut Context<'_, Self>,
    ) {
        self.show(DockPanel::Git, cx);
        self.git
            .update(cx, |git, cx| git.set_filter(project, paths, label, cx));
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
                        .flex_shrink_0()
                        .h_full()
                        .w(dock_width(metrics, window))
                        .overflow_hidden()
                        .side_surface(ui, metrics)
                        .child(view),
                )
            })
            .child(self.render_rail(active, cx))
    }
}
