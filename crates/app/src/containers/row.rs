//! Filas de la sección: stack de Compose (una línea, plegable) y contenedor
//! (dos líneas: servicio y puertos; debajo, estado e imagen).

use axf_containers::tree::Row;
use axf_containers::{Container, ContainerState};
use axf_ui::components::{Icon, IconSize, StatusDot, TabStatus, Tone, text_tooltip};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::theme::UiTokens;
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use super::{ContainersView, RowAction, Target, menu};
use crate::right_dock::parts::{self, clipped, highlighted};

/// Ancho del panel, en unidades de fuente, por debajo del cual la fila
/// prescinde de lo accesorio.
pub(super) const SLIM_UNITS: f32 = 19.0;
/// Ancho desde el que caben dos puertos.
const WIDE_UNITS: f32 = 28.0;

/// Lo que comparten todas las filas de un pintado.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowContext {
    /// La lista tiene el foco.
    pub(super) focused: bool,
    /// Ancho del panel en unidades de fuente.
    pub(super) units: f32,
}

impl RowContext {
    fn slim(self) -> bool {
        self.units < SLIM_UNITS
    }

    /// Puertos que se escriben en la fila; el resto se cuenta.
    fn ports(self) -> usize {
        if self.slim() {
            0
        } else if self.units < WIDE_UNITS {
            1
        } else {
            2
        }
    }
}

/// Color del estado de un contenedor.
pub(super) fn state_color(container: &Container, ui: UiTokens) -> Hsla {
    if container.is_failing() {
        return ui.danger;
    }
    match container.state {
        ContainerState::Running => ui.success,
        ContainerState::Paused => ui.warning,
        _ => ui.subtle,
    }
}

/// Un botón de fila: id, icono, tooltip y acción.
type Action = (&'static str, &'static str, String, RowAction);

fn stack_actions(active: usize) -> Vec<Action> {
    let mut list = vec![
        (
            "logs",
            icons::FILE_TEXT,
            "Ver logs del stack".to_owned(),
            RowAction::Logs,
        ),
        (
            "restart",
            icons::RESTART,
            "Reiniciar el stack".to_owned(),
            RowAction::StackRestart,
        ),
    ];
    if active > 0 {
        list.push((
            "stop",
            icons::STOP,
            "Detener el stack".to_owned(),
            RowAction::StackStop,
        ));
    }
    list
}

fn container_actions(container: &Container, slim: bool) -> Vec<Action> {
    let running = container.state == ContainerState::Running;
    let mut list = Vec::with_capacity(4);
    if running && let Some(url) = container.ports.iter().find_map(|port| port.url()) {
        list.push((
            "port",
            icons::EXTERNAL_LINK,
            format!("Abrir {url} · Ctrl+O"),
            RowAction::OpenPort(Some(url)),
        ));
    }
    list.push((
        "logs",
        icons::FILE_TEXT,
        "Ver logs · Enter".to_owned(),
        RowAction::Logs,
    ));
    if running && !slim {
        list.push((
            "shell",
            icons::TERMINAL,
            "Abrir shell · Ctrl+Enter".to_owned(),
            RowAction::Shell,
        ));
    }
    let (icon, tooltip) = if container.state.is_active() {
        (icons::STOP, "Detener · Espacio")
    } else {
        (icons::PLAYER_PLAY, "Arrancar · Espacio")
    };
    list.push(("toggle", icon, tooltip.to_owned(), RowAction::StartStop));
    list
}

impl ContainersView {
    pub(super) fn render_row(
        &self,
        index: usize,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };
        let Some(target) = self.target(row) else {
            return div().into_any_element();
        };
        let key = row.key(&self.shown);
        let frame = match (row, &target) {
            (
                Row::Stack {
                    name,
                    active,
                    total,
                    expanded,
                },
                _,
            ) => self.render_stack(index, &key, name, (*active, *total), *expanded, context, cx),
            (Row::Container { depth, .. }, Target::Container { container, owner }) => {
                self.render_container(index, &key, container, *owner, *depth > 0, context, cx)
            }
            _ => return div().into_any_element(),
        };
        let this = cx.entity().downgrade();
        let project = self.project;
        div()
            .id(("containers-item", index))
            .flex_shrink_0()
            .child(frame)
            .context_menu(move |popup, _, _| {
                menu::build(popup, this.clone(), target.clone(), project)
            })
            .into_any_element()
    }

    /// Marco común: selección, ratón encima y clic.
    fn row_frame(
        &self,
        index: usize,
        key: &str,
        two_lines: bool,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> Stateful<Div> {
        let metrics = theme::metrics(cx);
        let height = if two_lines {
            metrics.dock_row_height()
        } else {
            metrics.row_height()
        };
        let click_key = key.to_owned();
        parts::row_frame(
            format!("containers-row-{index}"),
            height,
            self.cursor.as_deref() == Some(key),
            context.focused,
            cx,
        )
        .pr(metrics.spacing_sm())
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            // La salida de una fila puede llegar tras la entrada en otra.
            if *hovered || this.hovered == Some(index) {
                this.hovered = hovered.then_some(index);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.select(click_key.clone(), cx);
            window.focus(&this.focus, cx);
            match this.cursor_target() {
                Some(Target::Stack(name)) => this.toggle_stack(&name, cx),
                Some(target) if event.click_count() == 2 => {
                    this.run(target, RowAction::Logs, window, cx);
                }
                _ => {}
            }
        }))
    }

    /// Etiqueta con el dueño si no es el proyecto actual (solo en «Todos»).
    fn owner_tag(
        &self,
        index: usize,
        owner: Option<ProjectId>,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        if !self.show_all || (owner.is_some() && owner == self.project) {
            return None;
        }
        let name = owner
            .and_then(|id| self.model.read(cx).workspace.project(id))
            .map_or_else(|| "sin proyecto".to_owned(), |project| project.name.clone());
        Some(
            parts::tag(name.clone(), None, Tone::Neutral, cx)
                .id(("containers-owner", index))
                .tooltip(text_tooltip(name))
                .into_any_element(),
        )
    }

    #[expect(clippy::too_many_arguments, reason = "datos de una fila ya desglosada")]
    fn render_stack(
        &self,
        index: usize,
        key: &str,
        name: &str,
        (active, total): (usize, usize),
        expanded: bool,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let busy = self.busy.contains(key);
        let hovered = self.hovered == Some(index) && !busy;
        let members = || {
            self.shown
                .iter()
                .zip(&self.shown_owners)
                .filter(|(container, _)| {
                    container
                        .compose
                        .as_ref()
                        .is_some_and(|compose| compose.project == name)
                })
        };
        let failing = members()
            .filter(|(container, _)| container.is_failing())
            .count();
        let owner = members().find_map(|(_, owner)| *owner);
        let trailing = if busy {
            StatusDot::new(TabStatus::Working).into_any_element()
        } else if hovered {
            self.render_actions(index, key, stack_actions(active), cx)
        } else {
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(metrics.spacing_xs())
                .when(failing > 0, |this| {
                    let label = if failing == 1 {
                        "1 caído".to_owned()
                    } else {
                        format!("{failing} caídos")
                    };
                    this.child(parts::tag(label, None, Tone::Danger, cx).flex_shrink_0())
                })
                .children(self.owner_tag(index, owner, cx))
                .into_any_element()
        };
        self.row_frame(index, key, false, context, cx)
            .gap(metrics.spacing_xs())
            .child(parts::chevron(expanded, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .child(Icon::new(icons::STACK).size(IconSize::Sm).color(ui.muted)),
            )
            .child(
                clipped()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if active > 0 || failing > 0 {
                        ui.text
                    } else {
                        ui.muted
                    })
                    .child(highlighted(name.to_owned(), self.filter.query(), cx)),
            )
            .child(
                parts::count(format!("{active}/{total}"), cx)
                    .id(("containers-count", index))
                    .tooltip(text_tooltip(format!("{active} de {total} en marcha"))),
            )
            .child(div().flex_1())
            .child(trailing)
            .into_any_element()
    }

    #[expect(clippy::too_many_arguments, reason = "datos de una fila ya desglosada")]
    fn render_container(
        &self,
        index: usize,
        key: &str,
        container: &Container,
        owner: Option<ProjectId>,
        nested: bool,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let query = self.filter.query();
        let stack_busy = container
            .compose
            .as_ref()
            .is_some_and(|compose| self.busy.contains(&format!("stack:{}", compose.project)));
        let busy = stack_busy || self.busy.contains(key);
        let hovered = self.hovered == Some(index) && !busy;
        let color = state_color(container, ui);
        let dimmed = !container.state.is_active() && !container.is_failing();
        let icon_box = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(metrics.dock_row_icon())
            .rounded(metrics.radius_md())
            .bg(ui.background.opacity(0.55))
            .border_1()
            .border_color(ui.divider)
            .map(|this| {
                if busy {
                    return this.child(StatusDot::new(TabStatus::Working));
                }
                this.child(
                    Icon::new(icons::CONTAINER)
                        .size(IconSize::Sm)
                        .color(if dimmed { ui.subtle } else { ui.muted }),
                )
                .child(
                    div()
                        .absolute()
                        .right(-metrics.spacing_xxs())
                        .bottom(-metrics.spacing_xxs())
                        .size(metrics.icon_xs() * 0.75)
                        .rounded(metrics.radius_full())
                        .border_1()
                        .border_color(ui.surface)
                        .bg(color),
                )
            });
        let tags = (!hovered && !busy).then(|| {
            let owner = if nested {
                None
            } else {
                self.owner_tag(index, owner, cx)
            };
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(metrics.spacing_xs())
                .children(owner)
                .children(self.render_ports(index, container, context.ports(), cx))
        });
        let state = if busy {
            "aplicando…".to_owned()
        } else {
            container.status_text()
        };
        let state_text = if container.is_failing() || container.state == ContainerState::Paused {
            color
        } else {
            ui.muted
        };
        let body = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .child(
                        clipped()
                            .flex_1()
                            .text_color(if dimmed { ui.muted } else { ui.text })
                            .child(highlighted(container.display_name().to_owned(), query, cx)),
                    )
                    .children(tags),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(metrics.palette_meta_size())
                    .text_color(ui.subtle)
                    .child(div().flex_shrink_0().text_color(state_text).child(state))
                    .child("·")
                    .child(clipped().flex_1().font_family(mono).child(highlighted(
                        container.image.clone(),
                        query,
                        cx,
                    ))),
            );
        let actions = hovered.then(|| {
            self.render_actions(index, key, container_actions(container, context.slim()), cx)
        });
        self.row_frame(index, key, true, context, cx)
            .gap(metrics.spacing_sm())
            .pl(metrics.spacing_xs())
            .when(nested, |this| {
                // Guía que une los servicios con su stack.
                this.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .justify_center()
                        .w(metrics.spacing_sm())
                        .h_full()
                        .child(div().w(metrics.hairline()).h_full().bg(ui.divider)),
                )
            })
            .child(icon_box)
            .child(body)
            .children(actions)
            .into_any_element()
    }

    /// Píldoras de los puertos: los `max` primeros y cuántos más hay.
    fn render_ports(
        &self,
        index: usize,
        container: &Container,
        max: usize,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mono = theme::state(cx).fonts.mono.clone();
        let mut pills: Vec<AnyElement> = container
            .ports
            .iter()
            .take(max)
            .map(|port| {
                parts::tag(port.label(), None, Tone::Neutral, cx)
                    .flex_shrink_0()
                    .font_family(mono.clone())
                    .into_any_element()
            })
            .collect();
        let extra = container.ports.len().saturating_sub(max);
        if extra > 0 {
            let all: Vec<String> = container.ports.iter().map(|port| port.label()).collect();
            let (label, icon) = if max == 0 {
                (extra.to_string(), Some(icons::PLUG_CONNECTED))
            } else {
                (format!("+{extra}"), None)
            };
            pills.push(
                parts::tag(label, icon, Tone::Neutral, cx)
                    .flex_shrink_0()
                    .id(("containers-ports", index))
                    .tooltip(text_tooltip(all.join(" · ")))
                    .into_any_element(),
            );
        }
        pills
    }

    /// Botones al pasar el ratón y el menú completo.
    fn render_actions(
        &self,
        index: usize,
        key: &str,
        actions: Vec<Action>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let buttons: Vec<_> = actions
            .into_iter()
            .map(|(name, icon, tooltip, action)| {
                let key = key.to_owned();
                parts::small_button(format!("containers-{name}-{index}"), icon, tooltip).on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select(key.clone(), cx);
                        window.focus(&this.focus, cx);
                        this.run_on_cursor(action.clone(), window, cx);
                    }),
                )
            })
            .collect();
        let key = key.to_owned();
        let more = parts::small_button(
            format!("containers-more-{index}"),
            icons::DOTS,
            "Más acciones · Shift+F10",
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.select(key.clone(), cx);
            this.open_keyboard_menu(window, cx);
        }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(theme::metrics(cx).hairline())
            .children(buttons)
            .child(more)
            .into_any_element()
    }
}
