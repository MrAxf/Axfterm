//! Pintado de la sección de contenedores: cabecera, confirmación, filas
//! virtualizadas, estados vacíos y menú de teclado.

use axf_containers::tree::Row;
use axf_containers::{CliError, Container, ContainerState};
use axf_ui::components::{
    Button, ControlSize, EmptyState, IconButton, IconSize, ListRow, Pill, SectionHeader, StatusDot,
    TabStatus, Tone,
};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, anchored, deferred, div, uniform_list,
};
use axf_ui::{icons, theme};

use super::{Confirm, ContainersView, Load, RowAction, Target, menu};
use crate::actions::{
    CONTAINERS_CONTEXT, ComposeDown, ComposeUp, RefreshContainers, containers as nav,
};

/// Puertos que se muestran en la fila; el resto queda en el menú.
const MAX_ROW_PORTS: usize = 1;

/// Estado visual de un contenedor.
fn status(container: &Container) -> TabStatus {
    if container
        .health
        .as_deref()
        .is_some_and(|health| health == "unhealthy")
    {
        return TabStatus::Error;
    }
    match container.state {
        ContainerState::Running => TabStatus::Running,
        ContainerState::Restarting | ContainerState::Removing => TabStatus::Working,
        ContainerState::Paused => TabStatus::Idle,
        ContainerState::Dead => TabStatus::Error,
        ContainerState::Created | ContainerState::Exited | ContainerState::Other => {
            TabStatus::Stopped
        }
    }
}

/// Título del estado vacío de un error del CLI.
fn error_title(error: &CliError) -> &'static str {
    match error {
        CliError::CliMissing(_) => "Docker no está instalado",
        CliError::DaemonDown(_) => "Docker no está en marcha",
        CliError::Timeout => "Docker no responde",
        CliError::Failed(_) => "No se pudieron leer los contenedores",
    }
}

impl ContainersView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let project_name = self
            .project
            .and_then(|id| self.model.read(cx).workspace.project(id))
            .map(|project| project.name.clone());
        let enabled = self.engine.is_some();
        let has_compose = enabled && self.has_compose();
        let this = cx.entity().downgrade();
        let button = |id: &'static str, icon: &'static str, tooltip: &'static str| {
            IconButton::new(id, icon)
                .size(ControlSize::Sm)
                .icon_size(IconSize::Md)
                .tooltip(tooltip)
        };
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .mt(metrics.spacing_xs())
            .mb(metrics.spacing_xs())
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(metrics.spacing_xs())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pl(metrics.spacing_xs())
                    .child(SectionHeader::new("Contenedores"))
                    .when_some(project_name, |this, name| {
                        let label = if self.show_all {
                            "todos los proyectos".to_owned()
                        } else {
                            name.to_string()
                        };
                        this.child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.muted)
                                .child(label),
                        )
                    }),
            )
            .when(has_compose, |header| {
                header
                    .child(
                        button("containers-up", icons::ARROW_BAR_UP, "Levantar Compose").on_click(
                            |_, window, cx| window.dispatch_action(Box::new(ComposeUp), cx),
                        ),
                    )
                    .child(
                        button("containers-down", icons::ARROW_BAR_DOWN, "Bajar Compose…")
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(ComposeDown), cx)
                            }),
                    )
            })
            .when(enabled, |header| {
                header
                    .child(
                        button(
                            "containers-all",
                            icons::FILTER,
                            if self.show_all {
                                "Ver solo los del proyecto"
                            } else {
                                "Ver todos los contenedores"
                            },
                        )
                        .when(self.show_all, |button| button.tone(Tone::Accent))
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.toggle_all(cx)).ok();
                        }),
                    )
                    .child(
                        button("containers-refresh", icons::RESTART, "Refrescar").on_click(
                            |_, window, cx| window.dispatch_action(Box::new(RefreshContainers), cx),
                        ),
                    )
            })
            .into_any_element()
    }

    /// Barra de confirmación de una acción destructiva.
    fn render_confirm(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let confirm = self.confirm.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (question, verb) = match confirm {
            Confirm::Remove { name, .. } => (
                format!("¿Eliminar «{name}»? Se detiene si está en marcha."),
                "Eliminar",
            ),
            Confirm::ComposeDown { stack: Some(stack) } => (
                format!("¿Bajar el stack «{stack}»? Se borran sus contenedores y redes."),
                "Bajar",
            ),
            Confirm::ComposeDown { stack: None } => (
                "¿Bajar el Compose del proyecto? Se borran sus contenedores y redes.".to_owned(),
                "Bajar",
            ),
        };
        let accept = cx.entity().downgrade();
        let cancel = accept.clone();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xs())
                .mx(metrics.spacing_sm())
                .mb(metrics.spacing_xs())
                .p(metrics.spacing_sm())
                .rounded(metrics.item_radius())
                .border_1()
                .border_color(Tone::Danger.color(ui).opacity(0.5))
                .bg(ui.danger_soft)
                .child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.text)
                        .child(question),
                )
                .child(
                    div()
                        .flex()
                        .gap(metrics.spacing_xs())
                        .child(
                            Button::new("containers-confirm", verb)
                                .danger()
                                .small()
                                .on_click(move |_, window, cx| {
                                    accept
                                        .update(cx, |this, cx| this.accept_confirm(window, cx))
                                        .ok();
                                }),
                        )
                        .child(
                            Button::new("containers-cancel", "Cancelar")
                                .ghost()
                                .small()
                                .on_click(move |_, _, cx| {
                                    cancel.update(cx, |this, cx| this.cancel_confirm(cx)).ok();
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_body(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.project.is_none() {
            return EmptyState::new(
                icons::CONTAINER,
                "Sin proyecto",
                "Abre una terminal en un proyecto para ver sus contenedores.",
            )
            .compact()
            .into_any_element();
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return crate::right_dock::ssh_unavailable(icons::CONTAINER);
        }
        if self.engine.is_none() {
            return EmptyState::new(
                icons::CONTAINER,
                "Contenedores está desactivado",
                "Actívalo para ver los contenedores de este proyecto.",
            )
            .compact()
            .action(
                Button::new("containers-enable", "Activar en Ajustes")
                    .icon(icons::SETTINGS)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(
                            Box::new(crate::actions::settings_section::Containers),
                            cx,
                        );
                    }),
            )
            .into_any_element();
        }
        match &self.load {
            Load::Idle | Load::Loading => {
                return EmptyState::new(icons::LOADER, "Consultando contenedores…", "")
                    .compact()
                    .into_any_element();
            }
            Load::Unavailable(error) => {
                let this = cx.entity().downgrade();
                let retry_in = self.backoff.as_secs();
                let detail = if retry_in > 0 {
                    format!("{} Reintento automático en {retry_in} s.", error.detail())
                } else {
                    error.detail()
                };
                return EmptyState::new(icons::ALERT_CIRCLE, error_title(error), detail)
                    .compact()
                    .action(
                        Button::new("containers-retry", "Reintentar")
                            .icon(icons::RESTART)
                            .small()
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.refresh(cx)).ok();
                            }),
                    )
                    .into_any_element();
            }
            Load::Ready => {}
        }
        if self.rows.is_empty() {
            let this = cx.entity().downgrade();
            let (title, detail) = if self.show_all {
                (
                    "Sin contenedores",
                    "El motor de contenedores no tiene ninguno.",
                )
            } else {
                (
                    "Sin contenedores en este proyecto",
                    "Aparecen los que lances desde sus terminales, con Compose en su carpeta o \
                     con montajes dentro de ella.",
                )
            };
            return EmptyState::new(icons::CONTAINER, title, detail)
                .compact()
                .when(!self.show_all, |state| {
                    state.action(
                        Button::new("containers-show-all", "Ver todos")
                            .ghost()
                            .small()
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.toggle_all(cx)).ok();
                            }),
                    )
                })
                .into_any_element();
        }
        let metrics = theme::metrics(cx);
        uniform_list(
            "containers-rows",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                let focused = this.focus.is_focused(window);
                range
                    .map(|index| this.render_row(index, focused, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .px(metrics.spacing_xs())
        .pb(metrics.spacing_sm())
        .into_any_element()
    }

    fn render_row(&self, index: usize, focused: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let Some(target) = self.target(&row) else {
            return div().into_any_element();
        };
        let key = row.key(&self.shown);
        let selected = self.cursor.as_deref() == Some(key.as_str());
        let busy = self.busy.contains(&key);
        let id = SharedString::from(format!("containers-row-{index}"));
        let this = cx.entity().downgrade();
        let list_row = match (&row, &target) {
            (
                Row::Stack {
                    name,
                    active,
                    total,
                    expanded,
                },
                _,
            ) => {
                let toggle = this.clone();
                let click = this.clone();
                let toggle_name = name.clone();
                let click_key = key.clone();
                let click_name = name.clone();
                let dot = if busy {
                    TabStatus::Working
                } else if *active > 0 {
                    TabStatus::Running
                } else {
                    TabStatus::Stopped
                };
                ListRow::new(id, name.clone())
                    .disclosure(Some(*expanded))
                    .disclosure_lane(true)
                    .icon(icons::STACK)
                    .detail(format!("{active}/{total}"))
                    .emphasis(true)
                    .dimmed(*active == 0)
                    .selected(selected)
                    .focused(selected && focused)
                    .trailing(StatusDot::new(dot))
                    .on_toggle(move |_, _, cx| {
                        toggle
                            .update(cx, |this, cx| this.toggle_stack(&toggle_name, cx))
                            .ok();
                    })
                    .on_click(move |_, _, cx| {
                        click
                            .update(cx, |this, cx| {
                                this.select(click_key.clone(), cx);
                                this.toggle_stack(&click_name, cx);
                            })
                            .ok();
                    })
            }
            (Row::Container { depth, .. }, Target::Container { container, owner }) => {
                let dot = if busy {
                    TabStatus::Working
                } else {
                    status(container)
                };
                let detail = match owner {
                    Some(owner) if self.show_all && Some(*owner) != self.project => self
                        .model
                        .read(cx)
                        .workspace
                        .project(*owner)
                        .map(|project| project.name.clone())
                        .unwrap_or_default(),
                    None if self.show_all => "sin proyecto".to_owned(),
                    _ => container.image.clone(),
                };
                let ports = container
                    .ports
                    .iter()
                    .take(MAX_ROW_PORTS)
                    .map(|port| Pill::new(port.label(), Tone::Neutral));
                let trailing = div()
                    .flex()
                    .items_center()
                    .gap(theme::metrics(cx).spacing_xxs())
                    .children(ports)
                    .child(StatusDot::new(dot));
                let click = this.clone();
                let click_key = key.clone();
                let click_target = target.clone();
                ListRow::new(id, container.display_name().to_owned())
                    .indent(*depth)
                    .disclosure_lane(true)
                    .icon(icons::CONTAINER)
                    .detail(detail)
                    .dimmed(!container.state.is_active())
                    .selected(selected)
                    .focused(selected && focused)
                    .trailing(trailing)
                    .actions(self.render_row_actions(index, &target, cx))
                    .on_click(move |event: &ClickEvent, window, cx| {
                        click
                            .update(cx, |this, cx| {
                                this.select(click_key.clone(), cx);
                                if event.click_count() == 2 {
                                    this.run(click_target.clone(), RowAction::Logs, window, cx);
                                }
                            })
                            .ok();
                    })
            }
            _ => return div().into_any_element(),
        };
        let project = self.project;
        let menu_target = target;
        div()
            .id(("containers-item", index))
            .child(list_row)
            .context_menu(move |popup, _, _| {
                menu::build(popup, this.clone(), menu_target.clone(), project)
            })
            .into_any_element()
    }

    /// Botones de hover: logs, shell y arrancar/detener.
    fn render_row_actions(
        &self,
        index: usize,
        target: &Target,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let Target::Container { container, .. } = target else {
            return div().into_any_element();
        };
        let running = container.state == ContainerState::Running;
        let active = container.state.is_active();
        let this = cx.entity().downgrade();
        let button = |name: &str, icon: &'static str, tooltip: &'static str, action: RowAction| {
            let this = this.clone();
            let target = target.clone();
            IconButton::new(
                SharedString::from(format!("containers-{name}-{index}")),
                icon,
            )
            .size(ControlSize::Xs)
            .icon_size(IconSize::Sm)
            .tooltip(tooltip)
            .on_click(move |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.run(target.clone(), action.clone(), window, cx)
                })
                .ok();
            })
        };
        div()
            .flex()
            .items_center()
            .child(button(
                "logs",
                icons::FILE_TEXT,
                "Ver logs",
                RowAction::Logs,
            ))
            .when(running, |actions| {
                actions.child(button(
                    "shell",
                    icons::TERMINAL_PROMPT,
                    "Abrir shell",
                    RowAction::Shell,
                ))
            })
            .child(if active {
                button("stop", icons::STOP, "Detener", RowAction::StartStop)
            } else {
                button(
                    "start",
                    icons::PLAYER_PLAY,
                    "Arrancar",
                    RowAction::StartStop,
                )
            })
            .into_any_element()
    }
}

impl Render for ContainersView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        let confirm = self.render_confirm(cx);
        div()
            .id("containers")
            .key_context(CONTAINERS_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::First, _, cx| this.move_cursor(isize::MIN, cx)))
            .on_action(cx.listener(|this, _: &nav::Last, _, cx| this.move_cursor(isize::MAX, cx)))
            .on_action(
                cx.listener(|this, _: &nav::Activate, window, cx| this.activate_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::Collapse, _, cx| this.collapse_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::Expand, _, cx| this.expand_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::OpenMenu, window, cx| {
                this.open_keyboard_menu(window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Shell, window, cx| {
                this.run_on_cursor(RowAction::Shell, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::StartStop, window, cx| {
                this.run_on_cursor(RowAction::StartStop, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Restart, window, cx| {
                let action = match this.cursor_target() {
                    Some(Target::Stack(_)) => RowAction::StackRestart,
                    _ => RowAction::Restart,
                };
                this.run_on_cursor(action, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Remove, window, cx| {
                let action = match this.cursor_target() {
                    Some(Target::Stack(_)) => RowAction::StackDown,
                    _ => RowAction::Remove,
                };
                this.run_on_cursor(action, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::CopyId, window, cx| {
                this.run_on_cursor(RowAction::CopyId, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::OpenPort, window, cx| {
                this.run_on_cursor(RowAction::OpenPort(None), window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Escape, _, cx| this.escape(cx)))
            .child(self.render_header(cx))
            .children(confirm)
            .child(self.render_body(cx))
            .children(keyboard_menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unhealthy_containers_show_as_errors() {
        let mut container = Container {
            id: "id".into(),
            name: "web".into(),
            image: "img".into(),
            state: ContainerState::Running,
            exit_code: None,
            health: Some("healthy".into()),
            created: None,
            ports: Vec::new(),
            binds: Vec::new(),
            compose: None,
        };
        assert_eq!(status(&container), TabStatus::Running);
        container.health = Some("unhealthy".into());
        assert_eq!(status(&container), TabStatus::Error);
        container.health = None;
        container.state = ContainerState::Exited;
        assert_eq!(status(&container), TabStatus::Stopped);
    }
}
