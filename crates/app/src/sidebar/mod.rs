//! Barra lateral: proyectos y sus terminales, con filtro por tipo
//! (Todo/Agentes/Shells) y navegación por teclado. Cada proyecto es un bloque
//! con sus terminales; el pie abre una terminal o un agente en el proyecto
//! actual y, al pasar el ratón por una tarjeta, una ficha a la derecha cuenta
//! todo de ella. La búsqueda de terminales vive en la paleta de comandos.
//!
//! Plegada queda un raíl estrecho con su toggle, la lupa de la paleta y un
//! avatar por proyecto.
//!
//! - `search_bar`: primera línea (toggle y buscador que abre la paleta).
//! - `rail`: raíl de la sidebar plegada.
//! - `rows`: modelo puro de filas.
//! - `detail`: textos de detalle de las tarjetas (contexto, actividad).
//! - `card`: marco común de las tarjetas de terminal.
//! - `shell_card` / `agent_card`: tarjeta de shell y de agente.
//! - `block`: bloque de un proyecto con la guía en árbol de sus terminales.
//! - `launcher`: abrir terminal o agente (pie, `T`/`A`).
//! - `peek`: ficha lateral de una terminal (hover o `I`).
//! - `render`: cabecera y filas.
//! - `reorder`: arrastrar proyectos y tarjetas (y Alt+↑/↓) para reordenar.

mod agent_card;
mod block;
mod card;
pub(crate) mod detail;
pub(crate) mod launcher;
pub(crate) mod peek;
mod rail;
mod render;
mod reorder;
pub(crate) mod rows;
mod search_bar;
mod shell_card;

use std::time::Duration;

use axf_agents::AgentState;
use axf_ui::components::SurfaceExt as _;
use axf_ui::gpui::{
    Anchor, AnyElement, Context, DragMoveEvent, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
};
use axf_ui::theme;

use crate::actions::{SIDEBAR_CONTEXT, sidebar as nav};
use crate::model::AppModel;
use crate::tab_info;
use launcher::OpenLauncher;
use peek::{PeekState, SharedGeometry, Slot};
use reorder::{CardDrag, Dragged, DropTarget, ProjectDrag};
use rows::{RowKey, SidebarFilter, SidebarRow, block_index, build_rows};

/// Cada cuánto se repinta el tiempo en curso de los agentes.
const ELAPSED_TICK: Duration = Duration::from_secs(1);

/// Cada cuántos ticks se repinta siempre, para que «hace N min» avance.
const AGO_TICKS: u32 = 10;

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidebarEvent {
    /// La sidebar suelta el foco (Esc): volver a la terminal.
    Dismiss,
}

/// Vista de la sidebar.
pub(crate) struct SidebarView {
    model: Entity<AppModel>,
    filter: SidebarFilter,
    /// Plegada: solo se pinta el raíl.
    collapsed: bool,
    focus: FocusHandle,
    /// Fila seleccionada con el teclado.
    cursor: Option<RowKey>,
    scroll: ScrollHandle,
    /// Destino de soltado bajo el puntero mientras se arrastra una fila.
    drop_target: Option<DropTarget>,
    /// Lanzador abierto desde el pie o con `A`.
    launcher: Option<OpenLauncher>,
    /// Cuándo se cerró el lanzador por un clic fuera: el mismo clic sobre
    /// el chevron no debe volver a abrirlo.
    launcher_closed_at: Option<std::time::Instant>,
    /// Límites del último pintado (sidebar, pie y tarjetas).
    geometry: SharedGeometry,
    /// Ficha lateral de una terminal.
    peek: PeekState,
}

impl std::fmt::Debug for SidebarView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SidebarView")
            .field("filter", &self.filter)
            .finish_non_exhaustive()
    }
}

impl axf_ui::gpui::EventEmitter<SidebarEvent> for SidebarView {}

impl Focusable for SidebarView {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SidebarView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // El tiempo en curso de los agentes y la última actividad avanzan
        // aunque el modelo no cambie.
        cx.spawn(async move |this, cx| {
            let mut tick: u32 = 0;
            loop {
                cx.background_executor().timer(ELAPSED_TICK).await;
                tick = (tick + 1) % AGO_TICKS;
                let alive = this.update(cx, |this, cx| {
                    if tick == 0 || this.has_running_agents(cx) {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            model,
            filter: SidebarFilter::All,
            collapsed: false,
            focus: cx.focus_handle(),
            cursor: None,
            scroll: ScrollHandle::new(),
            drop_target: None,
            launcher: None,
            launcher_closed_at: None,
            geometry: SharedGeometry::default(),
            peek: PeekState::default(),
        }
    }

    /// Cambia el filtro por tipo.
    pub(crate) fn set_filter(&mut self, filter: SidebarFilter, cx: &mut Context<'_, Self>) {
        self.filter = filter;
        cx.notify();
    }

    /// Pliega o despliega la sidebar (la ventana es dueña del estado).
    pub(crate) fn set_collapsed(&mut self, collapsed: bool, cx: &mut Context<'_, Self>) {
        if self.collapsed != collapsed {
            self.collapsed = collapsed;
            self.hide_peek(cx);
            cx.notify();
        }
    }

    /// Enfoca la lista para navegar con flechas.
    pub(crate) fn focus_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.cursor.is_none() {
            let focused = self.model.read(cx).workspace.focused().tab;
            self.cursor = focused
                .map(RowKey::Tab)
                .or_else(|| self.rows(cx).first().map(SidebarRow::key));
        }
        if let Some(index) = self.cursor.and_then(|key| block_index(&self.rows(cx), key)) {
            self.scroll.scroll_to_item(index);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn has_running_agents(&self, cx: &Context<'_, Self>) -> bool {
        let model = self.model.read(cx);
        model.workspace.tabs().any(|(tab, _)| {
            matches!(
                model.agents.state(tab),
                Some(AgentState::Working | AgentState::NeedsAttention)
            )
        })
    }

    fn rows(&self, cx: &Context<'_, Self>) -> Vec<SidebarRow> {
        let model = self.model.read(cx);
        let mut rows = build_rows(
            &model.workspace,
            |tab, data| tab_info::entry(model, tab, data, cx),
            self.filter,
        );
        // Un proyecto SSH muestra el nombre de su perfil, no su id.
        for row in &mut rows {
            if let SidebarRow::Project { id, host, .. } = row
                && let Some(project) = model.workspace.project(*id)
                && project.host.ssh_profile().is_some()
            {
                *host = Some(model.host_label(&project.host));
            }
        }
        rows
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let rows = self.rows(cx);
        if rows.is_empty() {
            return;
        }
        let current = self
            .cursor
            .and_then(|key| rows.iter().position(|row| row.key() == key));
        let next = match current {
            Some(index) => (index as isize + delta).clamp(0, rows.len() as isize - 1) as usize,
            None => 0,
        };
        let key = rows[next].key();
        self.cursor = Some(key);
        // La lista pinta un bloque por proyecto: se desplaza al del cursor.
        if let Some(index) = block_index(&rows, key) {
            self.scroll.scroll_to_item(index);
        }
        self.follow_cursor_peek(cx);
        cx.notify();
    }

    fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.cursor {
            Some(RowKey::Tab(tab)) => {
                self.model
                    .update(cx, |model, cx| model.activate_tab(tab, window, cx));
            }
            Some(RowKey::Project(project)) => {
                self.model
                    .update(cx, |model, cx| model.press_project(project, window, cx));
            }
            None => {}
        }
    }

    fn set_cursor_expanded(&mut self, expanded: bool, cx: &mut Context<'_, Self>) {
        let Some(RowKey::Project(project)) = self.cursor else {
            return;
        };
        let is_expanded = self.model.read(cx).workspace.is_expanded(project);
        if is_expanded != expanded {
            self.model
                .update(cx, |model, cx| model.toggle_project(project, cx));
        }
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        if self.collapsed {
            // Plegada solo queda el raíl, sobre el chrome.
            let rail = rail::render(&self.model, cx);
            return div().id("sidebar").size_full().child(rail);
        }
        let rows = self.rows(cx);
        let list_focused = self.focus.is_focused(window);
        let empty = rows.is_empty();
        let list: Vec<AnyElement> = self.render_blocks(&rows, list_focused, cx);
        let empty_state = empty.then(|| self.render_empty(cx));
        let dock = self.render_dock(cx);
        let launcher = self.launcher.as_ref().map(|menu| {
            deferred(
                anchored()
                    .anchor(Anchor::BottomLeft)
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        div()
            .id("sidebar")
            .key_context(SIDEBAR_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .side_surface(ui, metrics)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)))
            .on_action(
                cx.listener(|this, _: &nav::Activate, window, cx| this.activate_cursor(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &nav::Collapse, _, cx| this.set_cursor_expanded(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &nav::Expand, _, cx| this.set_cursor_expanded(true, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::Escape, _, cx| {
                this.hide_peek(cx);
                cx.emit(SidebarEvent::Dismiss);
            }))
            .on_action(cx.listener(|this, _: &nav::Peek, _, cx| this.toggle_peek_at_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::MoveUp, _, cx| this.move_cursor_row(false, cx)))
            .on_action(cx.listener(|this, _: &nav::MoveDown, _, cx| this.move_cursor_row(true, cx)))
            .on_action(cx.listener(|this, _: &nav::NewTerminal, window, cx| {
                this.new_terminal_at_cursor(window, cx);
            }))
            .on_action(cx.listener(|this, _: &nav::Launch, window, cx| {
                this.open_launcher_at_cursor(window, cx);
            }))
            .relative()
            .child(peek::track(&self.geometry, Slot::Sidebar))
            .child(search_bar::render(cx))
            .child(self.render_header(cx))
            .child(
                div()
                    .id("sidebar-list")
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .flex_1()
                    .min_h_0()
                    // Aire para el halo del bloque actual.
                    .px(metrics.spacing_sm())
                    .pt(metrics.spacing_xxs())
                    .pb(metrics.spacing_sm())
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .on_drag_move(
                        cx.listener(|this, event: &DragMoveEvent<ProjectDrag>, _, cx| {
                            this.leave_list(event, cx);
                        }),
                    )
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<CardDrag>, _, cx| {
                        this.leave_list(event, cx);
                    }))
                    .on_drop(cx.listener(|this, drag: &ProjectDrag, _, cx| {
                        this.drop_dragged(Dragged::Project(drag.project), cx);
                    }))
                    .on_drop(cx.listener(|this, drag: &CardDrag, _, cx| {
                        let dragged = Dragged::Tab {
                            tab: drag.tab,
                            project: drag.project,
                        };
                        this.drop_dragged(dragged, cx);
                    }))
                    .children(list)
                    .children(empty_state),
            )
            .children(dock)
            .children(launcher)
    }
}
