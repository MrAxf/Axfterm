//! Pintado de la sección de puertos: cabecera, filtro, confirmación, lista y
//! estados vacíos.

use axf_ports::PortsError;
use axf_ui::components::{Button, EmptyState, MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
};
use axf_ui::{icons, theme};

use super::row::{RowContext, SLIM_UNITS};
use super::{Confirm, Load, PortsView, RowAction};
use crate::actions::{PORTS_CONTEXT, RefreshPorts, ports as nav, settings_section};
use crate::right_dock::filter::{self, FilterHost as _};
use crate::right_dock::header::{self, HeaderContext};
use crate::right_dock::parts::{self, ConfirmText};

/// Título del estado vacío de un error de lectura.
fn error_title(error: &PortsError) -> &'static str {
    match error {
        PortsError::Unsupported => "No disponible en esta plataforma",
        _ => "No se pudieron leer los puertos",
    }
}

/// Menú «⋯» de la cabecera.
fn more_menu() -> AnyElement {
    KitButton::new("ports-more")
        .icon(KitIcon::default().path(icons::DOTS))
        .ghost()
        .small()
        .tooltip("Más opciones")
        .dropdown_menu(|menu, _, _| {
            menu.entry(
                MenuEntry::new("Ajustes de Puertos…")
                    .icon(icons::SETTINGS)
                    .action(Box::new(settings_section::Ports)),
            )
        })
        .into_any_element()
}

impl PortsView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let context = HeaderContext::for_project(self.model.read(cx), self.project);
        let mut actions = Vec::with_capacity(2);
        if self.enabled {
            actions.push(header::action(
                "ports-refresh",
                icons::RESTART,
                "Refrescar",
                Some("ports.refresh"),
                |_, window, cx| window.dispatch_action(Box::new(RefreshPorts), cx),
                cx,
            ));
        }
        actions.push(more_menu());
        header::render(icons::PLUG_CONNECTED, "Puertos", context, actions, cx)
    }

    /// Lo que se enseña en vez de la lista y su filtro: desactivado, leyendo
    /// o con error.
    fn render_unavailable(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if !self.enabled {
            return Some(
                EmptyState::new(
                    icons::PLUG_CONNECTED,
                    "Puertos está desactivado",
                    "Actívalo para ver los servidores que escuchan en este proyecto.",
                )
                .ring()
                .action(
                    Button::new("ports-enable", "Activar en Ajustes")
                        .icon(icons::SETTINGS)
                        .small()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(settings_section::Ports), cx);
                        }),
                )
                .into_any_element(),
            );
        }
        match &self.load {
            Load::Ready => None,
            Load::Idle | Load::Loading => {
                Some(parts::skeleton("ports-loading", "Leyendo puertos…", cx))
            }
            Load::Unavailable(error) => {
                let retry_in = self.backoff.as_secs();
                let detail = if retry_in > 0 && *error != PortsError::Unsupported {
                    format!("{error}. Reintento automático en {retry_in} s.")
                } else {
                    error.to_string()
                };
                Some(
                    EmptyState::new(icons::ALERT_CIRCLE, error_title(error), detail)
                        .ring()
                        .danger()
                        .action(
                            Button::new("ports-retry", "Reintentar")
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
        let Confirm::Kill { label, pid, .. } = self.confirm.as_ref()?;
        let text = ConfirmText {
            question: "¿Cerrar este proceso?".to_owned(),
            subject: Some(format!("{label} (PID {pid})")),
            detail: "Se fuerza su cierre y el de sus hijos; lo que no haya guardado se pierde."
                .to_owned(),
            verb: "Cerrar proceso",
        };
        Some(parts::confirm_card(
            "ports",
            text,
            cx.listener(|this, _, _, cx| this.cancel_confirm(cx)),
            cx.listener(|this, _, _, cx| this.accept_confirm(cx)),
            cx,
        ))
    }

    /// Lista vacía: sin coincidencias, en un proyecto SSH o sin puertos.
    fn render_empty(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let all = self.showing_all();
        let query = self.filter.query();
        let show_all = |label: String, cx: &mut Context<'_, Self>| {
            Button::new("ports-show-all", label)
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.set_scope(true, cx)))
        };
        if !query.is_empty() {
            let state = EmptyState::new(
                icons::SEARCH,
                "Sin coincidencias",
                format!(
                    "Nada coincide con «{query}»{}.",
                    if all { "" } else { " en este proyecto" }
                ),
            )
            .ring();
            return if !all && self.scope.total > 0 {
                state.action(show_all(format!("Ver {} en Todos", self.scope.total), cx))
            } else {
                state.action(
                    Button::new("ports-clear-filter", "Limpiar el filtro")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            filter::clear(this, window, cx);
                        })),
                )
            }
            .into_any_element();
        }
        if all {
            return EmptyState::new(
                icons::PLUG_CONNECTED,
                "Sin puertos en escucha",
                "Ningún proceso escucha en un puerto TCP.",
            )
            .ring()
            .into_any_element();
        }
        let (icon, title, detail) = if crate::right_dock::is_ssh(self.model.read(cx), self.project)
        {
            (
                icons::SERVER,
                "No disponible en proyectos SSH",
                "Los puertos de la máquina remota no se leen; «Todos» muestra los locales.",
            )
        } else {
            (
                icons::PLUG_CONNECTED,
                "Sin puertos en este proyecto",
                "Aparecen los que abran sus terminales, los procesos que trabajen en su \
                     carpeta y los contenedores del proyecto.",
            )
        };
        EmptyState::new(icon, title, detail)
            .ring()
            .action(show_all("Ver todos".to_owned(), cx))
            .into_any_element()
    }

    fn render_list(&self, units: f32, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.items.is_empty() {
            return self.render_empty(cx);
        }
        let metrics = theme::metrics(cx);
        let context = RowContext {
            focused: self.focus.is_focused(window),
            slim: units < SLIM_UNITS,
        };
        let rows: Vec<AnyElement> = (0..self.items.len())
            .map(|index| self.render_item(index, context, cx))
            .collect();
        div()
            .id("ports-rows")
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

impl Render for PortsView {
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
        let bar = ready.then(|| {
            let scope = self.project.is_some().then_some(self.scope);
            filter::render_bar(self, scope, units, window, cx)
        });
        let confirm = if ready { self.render_confirm(cx) } else { None };
        let body = match unavailable {
            Some(unavailable) => unavailable,
            None => self.render_list(units, window, cx),
        };
        div()
            .id("ports")
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_header(cx))
            .children(bar)
            .children(confirm)
            .child(
                div()
                    .id("ports-list")
                    .key_context(PORTS_CONTEXT)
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
                    .on_action(cx.listener(|this, _: &nav::Kill, window, cx| {
                        this.run_on_cursor(RowAction::Kill, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::CopyUrl, window, cx| {
                        this.run_on_cursor(RowAction::CopyUrl, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::GoToTerminal, window, cx| {
                        this.run_on_cursor(RowAction::GoToTerminal, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::Escape, window, cx| {
                        if this.confirm.is_none() && !this.filter.query().is_empty() {
                            filter::clear(this, window, cx);
                        } else {
                            this.escape(cx);
                        }
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if this.load == Load::Ready && this.enabled {
                            filter::type_to_filter(this, event, window, cx);
                        }
                    }))
                    .child(body),
            )
            .children(keyboard_menu)
    }
}
