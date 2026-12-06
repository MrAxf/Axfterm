//! Panel derecho: una fila de secciones arriba y la vista activa debajo.
//! Solo tiene dos estados, abierto o cerrado, que conmuta el botón de la
//! barra de título (alineado con su borde izquierdo) o `dock.toggle`. Cada
//! sección es una entrada de [`DockPanel`]; pulsar su icono solo cambia de
//! sección. La sección y la visibilidad se guardan en la sesión.

use axf_ui::components::{ControlSize, IconButton, IconSize, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _,
    Pixels, Render, Styled as _, Subscription, Window, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use crate::containers::{ContainersEvent, ContainersView};
use crate::explorer::{ExplorerEvent, ExplorerView};
use crate::model::AppModel;
use crate::ports::{PortsEvent, PortsView};
use crate::titlebar;

/// Ancho del panel en la base de 14 px (se escala con la fuente).
const PANEL_BASE_WIDTH: f32 = 280.0;

/// Ancho del panel: lo comparten el dock y la barra de título, para que el
/// toggle caiga justo en su borde izquierdo.
pub(crate) fn dock_width(metrics: UiMetrics, window: &Window) -> Pixels {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightDockEvent {
    /// La vista suelta el foco: volver a la terminal.
    Dismiss,
}

/// Vista del panel derecho.
pub(crate) struct RightDockView {
    model: Entity<AppModel>,
    explorer: Entity<ExplorerView>,
    containers: Entity<ContainersView>,
    ports: Entity<PortsView>,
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
        ];
        Self {
            model,
            explorer,
            containers,
            ports,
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

    /// Fila de secciones en la parte superior del panel.
    fn render_sections(&self, active: DockPanel, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let buttons = PANELS.iter().map(|(panel, id, icon, label, command)| {
            let panel = *panel;
            let is_active = active == panel;
            let this = cx.entity().downgrade();
            div()
                .relative()
                .flex()
                .items_center()
                .h_full()
                .child(
                    IconButton::new(format!("dock-{id}"), icon)
                        .size(ControlSize::Md)
                        .icon_size(IconSize::Lg)
                        .when(is_active, |button| button.tone(Tone::Accent))
                        .tooltip(titlebar::tooltip(label, command, cx))
                        .aria_label(*label)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.show(panel, cx)).ok();
                        }),
                )
                .when(is_active, |this| {
                    // Subrayado de acento, como la pestaña activa.
                    this.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(metrics.spacing_xs())
                            .right(metrics.spacing_xs())
                            .h(metrics.selection_bar())
                            .rounded(metrics.radius_full())
                            .bg(ui.accent),
                    )
                })
        });
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_md() + metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .children(buttons)
            .into_any_element()
    }
}

impl Render for RightDockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let model = self.model.read(cx);
        if !model.dock_visible() {
            return div().into_any_element();
        }
        let active = model.dock_panel();
        let view = match active {
            DockPanel::Explorer => self.explorer.clone().into_any_element(),
            DockPanel::Containers => self.containers.clone().into_any_element(),
            DockPanel::Ports => self.ports.clone().into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .h_full()
            .w(dock_width(metrics, window))
            .bg(ui.chrome)
            .child(self.render_sections(active, cx))
            .child(div().flex_1().min_h_0().child(view))
            .into_any_element()
    }
}
