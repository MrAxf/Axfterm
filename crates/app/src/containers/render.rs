//! Pintado de la sección de contenedores: cabecera, filtro, tarjeta de
//! Compose, confirmación, lista y estados vacíos.

use axf_containers::CliError;
use axf_ui::components::{Button, EmptyState, MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
};
use axf_ui::{icons, theme};

use super::row::RowContext;
use super::{Confirm, ContainersView, Load, RowAction, Target};
use crate::actions::{
    self, CONTAINERS_CONTEXT, RefreshContainers, containers as nav, settings_section,
};
use crate::right_dock::filter::{self, FilterHost as _};
use crate::right_dock::header::{self, HeaderContext};
use crate::right_dock::parts::{self, ConfirmText};

/// Título del estado vacío de un error del CLI.
fn error_title(error: &CliError) -> &'static str {
    match error {
        CliError::CliMissing(_) => "Docker no está instalado",
        CliError::DaemonDown(_) => "Docker no está en marcha",
        CliError::Timeout => "Docker no responde",
        CliError::Failed(_) => "No se pudieron leer los contenedores",
    }
}

/// Menú «⋯» de la cabecera: Compose, si lo hay, y ajustes.
fn more_menu(compose: bool) -> AnyElement {
    KitButton::new("containers-more")
        .icon(KitIcon::default().path(icons::DOTS))
        .ghost()
        .small()
        .tooltip("Más opciones")
        .dropdown_menu(move |menu, _, cx| {
            let menu = if compose {
                menu.entry(
                    actions::menu_entry("containers.compose_up", cx)
                        .label("Levantar Compose")
                        .icon(icons::ARROW_BAR_UP),
                )
                .entry(
                    actions::menu_entry("containers.compose_down", cx)
                        .label("Bajar Compose…")
                        .icon(icons::ARROW_BAR_DOWN),
                )
                .separator()
            } else {
                menu
            };
            menu.entry(
                MenuEntry::new("Ajustes de Contenedores…")
                    .icon(icons::SETTINGS)
                    .action(Box::new(settings_section::Containers)),
            )
        })
        .into_any_element()
}

impl ContainersView {
    fn render_header(&self, ready: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let context = HeaderContext::for_project(self.model.read(cx), self.project);
        let mut actions = Vec::with_capacity(2);
        if self.engine.is_some() {
            actions.push(header::action(
                "containers-refresh",
                icons::RESTART,
                "Refrescar",
                Some("containers.refresh"),
                |_, window, cx| window.dispatch_action(Box::new(RefreshContainers), cx),
                cx,
            ));
        }
        actions.push(more_menu(ready && self.has_compose()));
        header::render(icons::CONTAINER, "Contenedores", context, actions, cx)
    }

    /// Lo que se enseña en vez de la lista y su filtro. `None` si hay lista.
    fn render_unavailable(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if self.project.is_none() {
            return Some(
                EmptyState::new(
                    icons::CONTAINER,
                    "Sin proyecto",
                    "Abre una terminal en un proyecto para ver sus contenedores.",
                )
                .ring()
                .into_any_element(),
            );
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return Some(crate::right_dock::ssh_unavailable(icons::CONTAINER));
        }
        if self.engine.is_none() {
            return Some(
                EmptyState::new(
                    icons::CONTAINER,
                    "Contenedores está desactivado",
                    "Actívalo para ver los contenedores de este proyecto.",
                )
                .ring()
                .action(
                    Button::new("containers-enable", "Activar en Ajustes")
                        .icon(icons::SETTINGS)
                        .small()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(settings_section::Containers), cx);
                        }),
                )
                .into_any_element(),
            );
        }
        match &self.load {
            Load::Ready => None,
            Load::Idle | Load::Loading => Some(parts::skeleton(
                "containers-loading",
                "Consultando contenedores…",
                cx,
            )),
            Load::Unavailable(error) => {
                let retry_in = self.backoff.as_secs();
                let detail = if retry_in > 0 {
                    format!("{} Reintento automático en {retry_in} s.", error.detail())
                } else {
                    error.detail()
                };
                Some(
                    EmptyState::new(icons::ALERT_CIRCLE, error_title(error), detail)
                        .ring()
                        .danger()
                        .action(
                            Button::new("containers-retry", "Reintentar")
                                .icon(icons::RESTART)
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                        )
                        .into_any_element(),
                )
            }
        }
    }

    fn render_confirm(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        const DOWN: &str = "Se borran sus contenedores y redes.";
        let (question, subject, detail, verb) = match self.confirm.as_ref()? {
            Confirm::Remove { id, name } => {
                let active = self
                    .containers
                    .iter()
                    .any(|container| &container.id == id && container.state.is_active());
                let detail = if active {
                    "Está en marcha: se detiene antes de eliminarlo."
                } else {
                    "Ya está detenido."
                };
                (
                    "¿Eliminar este contenedor?",
                    name.clone(),
                    detail,
                    "Eliminar",
                )
            }
            Confirm::ComposeDown { stack: Some(stack) } => {
                ("¿Bajar este stack?", stack.clone(), DOWN, "Bajar")
            }
            Confirm::ComposeDown { stack: None } => (
                "¿Bajar el Compose del proyecto?",
                self.compose_file.unwrap_or("Compose").to_owned(),
                DOWN,
                "Bajar",
            ),
        };
        let text = ConfirmText {
            question: question.to_owned(),
            subject: Some(subject),
            detail: detail.to_owned(),
            verb,
        };
        Some(parts::confirm_card(
            "containers",
            text,
            cx.listener(|this, _, _, cx| this.cancel_confirm(cx)),
            cx.listener(|this, _, window, cx| this.accept_confirm(window, cx)),
            cx,
        ))
    }

    /// Lista vacía: sin coincidencias o sin contenedores.
    fn render_empty(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let query = self.filter.query();
        let show_all = |label: String, cx: &mut Context<'_, Self>| {
            Button::new("containers-show-all", label)
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.set_scope(true, cx)))
        };
        if !query.is_empty() {
            let state = EmptyState::new(
                icons::SEARCH,
                "Sin coincidencias",
                format!(
                    "Nada coincide con «{query}»{}.",
                    if self.show_all {
                        ""
                    } else {
                        " en este proyecto"
                    }
                ),
            )
            .ring();
            return if !self.show_all && self.scope.total > 0 {
                state.action(show_all(format!("Ver {} en Todos", self.scope.total), cx))
            } else {
                state.action(
                    Button::new("containers-clear-filter", "Limpiar el filtro")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            filter::clear(this, window, cx);
                        })),
                )
            }
            .into_any_element();
        }
        if self.show_all {
            return EmptyState::new(
                icons::CONTAINER,
                "Sin contenedores",
                "El motor de contenedores no tiene ninguno.",
            )
            .ring()
            .into_any_element();
        }
        EmptyState::new(
            icons::CONTAINER,
            "Sin contenedores en este proyecto",
            "Aparecen los que lances desde sus terminales, con Compose en su carpeta o con \
             montajes dentro de ella.",
        )
        .ring()
        .action(show_all("Ver todos".to_owned(), cx))
        .into_any_element()
    }

    fn render_list(&self, units: f32, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.rows.is_empty() {
            return self.render_empty(cx);
        }
        let metrics = theme::metrics(cx);
        let context = RowContext {
            focused: self.focus.is_focused(window),
            units,
        };
        let rows: Vec<AnyElement> = (0..self.rows.len())
            .map(|index| self.render_row(index, context, cx))
            .collect();
        div()
            .id("containers-rows")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(metrics.hairline())
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(metrics.spacing_sm())
            .pt(metrics.spacing_xxs())
            .pb(metrics.spacing_sm())
            .children(rows)
            .into_any_element()
    }
}

impl Render for ContainersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let units = filter::panel_units(self.model.read(cx).dock_width(), window, cx);
        filter::ensure(self, window, cx);
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        let unavailable = self.render_unavailable(cx);
        let ready = unavailable.is_none();
        let bar = ready.then(|| filter::render_bar(self, Some(self.scope), units, window, cx));
        let compose = if ready {
            self.render_compose(units, cx)
        } else {
            None
        };
        let confirm = if ready { self.render_confirm(cx) } else { None };
        let body = match unavailable {
            Some(unavailable) => unavailable,
            None => self.render_list(units, window, cx),
        };
        div()
            .id("containers")
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_header(ready, cx))
            .children(bar)
            .children(compose)
            .children(confirm)
            .child(
                div()
                    .id("containers-list")
                    .key_context(CONTAINERS_CONTEXT)
                    .track_focus(&self.focus)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
                    .on_action(
                        cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &nav::First, _, cx| this.move_cursor(isize::MIN, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &nav::Last, _, cx| this.move_cursor(isize::MAX, cx)),
                    )
                    .on_action(cx.listener(|this, _: &nav::Activate, window, cx| {
                        this.activate_cursor(window, cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &nav::Collapse, _, cx| this.collapse_cursor(cx)),
                    )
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
                    .on_action(cx.listener(|this, _: &nav::Escape, window, cx| {
                        if this.confirm.is_none() && !this.filter.query().is_empty() {
                            filter::clear(this, window, cx);
                        } else {
                            this.escape(cx);
                        }
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if this.load == Load::Ready && this.engine.is_some() {
                            filter::type_to_filter(this, event, window, cx);
                        }
                    }))
                    .child(body),
            )
            .children(keyboard_menu)
    }
}
