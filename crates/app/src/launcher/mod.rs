//! Lanzador: abrir una terminal, un agente o una acción del panel.
//!
//! Popover con filtro (prototipo `docs/design/tabs/`, `launcherHtml`): grupos
//! Terminal / Agente / Panel, icono por perfil, cuota de cada agente y el
//! atajo que hace lo mismo; ↑↓ eligen, Enter abre y Esc cierra. Lo abren el
//! pie de la sidebar (y su tecla `A`), que abre en un proyecto, y el `⌄` de
//! cada tira de pestañas, que abre en su panel y añade el grupo Panel.
//!
//! - `items`: qué se ofrece y cómo se filtra (puro).

pub(crate) mod items;

use axf_ui::brand;
use axf_ui::components::{
    ControlSize, IconSize, Kbd, ProfileIcon, ProfileIconSource, ProgressBar, SectionHeader,
    SurfaceExt as _, TextField, quota_tone,
};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};
use axf_workspace::{PaneId, ProjectId};

use crate::actions::{self, LAUNCHER_CONTEXT, palette as nav};
use crate::model::AppModel;
use items::{Choice, Item, LaunchChoices, filter};

/// Margen en el que un clic sobre el botón que abre el lanzador es el mismo
/// clic que lo acaba de cerrar (el lanzador se cierra al pulsar fuera).
const REOPEN_GUARD: std::time::Duration = std::time::Duration::from_millis(250);

/// `true` si el lanzador se cerró hace un instante: el botón que lo abre no
/// debe reabrirlo con el mismo clic.
pub(crate) fn just_closed(closed_at: Option<std::time::Instant>) -> bool {
    closed_at.is_some_and(|at| at.elapsed() < REOPEN_GUARD)
}

/// Eventos hacia quien aloja el lanzador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LauncherEvent {
    /// Cerrar sin abrir nada: el foco vuelve a quien lo abrió.
    Dismiss,
    /// Se abrió algo: el foco ya está donde debe.
    Done,
}

/// Popover del lanzador.
pub(crate) struct LauncherPopover {
    model: Entity<AppModel>,
    project: ProjectId,
    /// Panel en el que se abre (desde una tira de pestañas).
    pane: Option<PaneId>,
    items: Vec<Item>,
    /// Índices de `items` visibles con el filtro actual.
    visible: Vec<usize>,
    /// Posición en `visible`.
    selected: usize,
    input: Entity<InputState>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl std::fmt::Debug for LauncherPopover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LauncherPopover")
            .field("project", &self.project)
            .field("pane", &self.pane)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<LauncherEvent> for LauncherPopover {}

impl Focusable for LauncherPopover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl LauncherPopover {
    /// Lanzador para `project` (o para el panel `pane`, si se da). Enfoca el
    /// filtro.
    pub(crate) fn new(
        model: Entity<AppModel>,
        project: ProjectId,
        pane: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (choices, placeholder) = {
            let model = model.read(cx);
            let choices = LaunchChoices::of(model, project, pane.is_some(), cx);
            let placeholder = match (pane, model.workspace.project(project)) {
                (None, Some(project)) => format!("Abrir en {}…", project.name),
                _ => "Abrir en este panel…".to_owned(),
            };
            (choices, placeholder)
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.refilter(cx),
            InputEvent::PressEnter { .. } => this.accept(window, cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let visible = filter(&choices.items, "");
        Self {
            model,
            project,
            pane,
            items: choices.items,
            visible,
            selected: 0,
            input,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Enfoca el filtro.
    pub(crate) fn focus_input(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input.update(cx, |state, cx| state.focus(window, cx));
    }

    fn refilter(&mut self, cx: &mut Context<'_, Self>) {
        let query = self.input.read(cx).value().to_string();
        self.visible = filter(&self.items, &query);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn step(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.visible.is_empty() {
            return;
        }
        let len = self.visible.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.scroll.scroll_to_item(self.child_index(self.selected));
        cx.notify();
    }

    /// Posición en la lista pintada (con cabeceras) de la fila `position`.
    fn child_index(&self, position: usize) -> usize {
        let headers = self
            .visible
            .iter()
            .take(position + 1)
            .enumerate()
            .filter(|(at, index)| {
                *at == 0 || self.items[self.visible[at - 1]].group != self.items[**index].group
            })
            .count();
        position + headers
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(item) = self
            .visible
            .get(self.selected)
            .and_then(|index| self.items.get(*index))
        else {
            return;
        };
        let choice = item.choice.clone();
        let pane = self.pane;
        // Desde el pie se abre en el proyecto; desde una tira, en su panel.
        let project = pane.is_none().then_some(self.project);
        cx.emit(LauncherEvent::Done);
        match choice {
            Choice::Shell(profile) => {
                self.model.update(cx, |model, cx| {
                    model.new_tab(project, Some(profile), pane, window, cx);
                });
            }
            Choice::Agent(kind) => {
                self.model.update(cx, |model, cx| {
                    model.launch_agent(&kind, project, pane, window, cx);
                });
            }
            Choice::Action(id) => {
                if let Some(pane) = pane {
                    self.model
                        .update(cx, |model, cx| model.activate_pane(pane, window, cx));
                }
                if let Some(spec) = actions::find(id) {
                    window.dispatch_action((spec.build)(), cx);
                }
            }
        }
    }

    fn render_row(&self, position: usize, item: &Item, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let selected = position == self.selected;
        let quota = item.quota.as_ref().map(|quota| {
            div()
                .flex_shrink_0()
                .w(metrics.launcher_quota_width())
                .child(
                    ProgressBar::new((quota.used * 100.0).round().clamp(0.0, 100.0) as u8)
                        .tone(quota_tone(quota.used)),
                )
        });
        div()
            .id(("launcher-item", position))
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .rounded(metrics.radius_sm())
            .cursor_pointer()
            .when(selected, |this| this.bg(ui.accent_soft))
            .when(!selected, |this| {
                this.hover(move |this| this.bg(ui.ghost_hover))
            })
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if this.selected != position {
                    this.selected = position;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = position;
                this.accept(window, cx);
            }))
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(item.icon))
                    .size(IconSize::Sm)
                    .color(brand::icon_color(
                        item.icon,
                        if selected { ui.text } else { ui.muted },
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(item.label.clone()),
            )
            .children(quota)
            .children(item.keys.clone().map(Kbd::new))
            .into_any_element()
    }
}

/// Pista del pie: tecla y lo que hace.
fn hint(keys: &'static str, label: &'static str, cx: &App) -> impl IntoElement {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .child(Kbd::new(keys))
        .child(label)
}

impl Render for LauncherPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mut list: Vec<AnyElement> = Vec::with_capacity(self.visible.len() + 3);
        let mut last = None;
        let visible = self.visible.clone();
        for (position, index) in visible.into_iter().enumerate() {
            let Some(item) = self.items.get(index).cloned() else {
                continue;
            };
            if last != Some(item.group) {
                list.push(
                    div()
                        .px(metrics.spacing_xs())
                        .pt(metrics.spacing_sm())
                        .pb(metrics.spacing_xxs())
                        .child(SectionHeader::new(item.group.title()))
                        .into_any_element(),
                );
                last = Some(item.group);
            }
            list.push(self.render_row(position, &item, cx));
        }
        let empty: Option<SharedString> = self.visible.is_empty().then(|| {
            format!(
                "Nada coincide con «{}».",
                self.input.read(cx).value().trim()
            )
            .into()
        });
        let max_height = metrics.palette_list_max_height(window.viewport_size().height, false);
        div()
            .id("launcher")
            .key_context(LAUNCHER_CONTEXT)
            .track_focus(&self.focus)
            .occlude()
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Accept, window, cx| this.accept(window, cx)))
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(LauncherEvent::Dismiss)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(LauncherEvent::Dismiss)))
            .w(metrics.launcher_width())
            .flex()
            .flex_col()
            .p(metrics.spacing_sm())
            .overlay_surface(ui, metrics)
            .text_size(metrics.text_md())
            .text_color(ui.text)
            .child(
                TextField::new(self.input.clone())
                    .size(ControlSize::Sm)
                    .prefix_icon(icons::SEARCH)
                    .aria_label("Filtrar perfiles, agentes y acciones")
                    .full_width(),
            )
            .child(
                div()
                    .id("launcher-list")
                    .flex()
                    .flex_col()
                    .max_h(max_height * 0.6)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(list)
                    .when_some(empty, |this, empty| {
                        this.child(
                            div()
                                .px(metrics.spacing_sm())
                                .py(metrics.spacing_md())
                                .text_color(ui.subtle)
                                .child(empty),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(metrics.spacing_md())
                    .mt(metrics.spacing_sm())
                    .pt(metrics.spacing_sm())
                    .px(metrics.spacing_xs())
                    .border_t_1()
                    .border_color(ui.divider)
                    .text_size(metrics.text_xs())
                    .text_color(ui.subtle)
                    .child(hint("↑↓", "elegir", cx))
                    .child(hint("Enter", "abrir", cx))
                    .child(hint("Esc", "cerrar", cx)),
            )
    }
}
