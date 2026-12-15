//! Pintado de la sección de puertos: cabecera, confirmación, filas
//! virtualizadas, estados vacíos y menú de teclado.

use axf_ports::PortsError;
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

use super::{Confirm, Load, PortRow, PortsView, RowAction, menu};
use crate::actions::{PORTS_CONTEXT, RefreshPorts, ports as nav};

/// Título del estado vacío de un error de lectura.
fn error_title(error: &PortsError) -> &'static str {
    match error {
        PortsError::Unsupported => "No disponible en esta plataforma",
        _ => "No se pudieron leer los puertos",
    }
}

impl PortsView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let project_name = self
            .project
            .and_then(|id| self.model.read(cx).workspace.project(id))
            .map(|project| project.name.clone());
        let label = if self.showing_all() {
            Some("todos los proyectos".to_owned())
        } else {
            project_name.map(|name| name.to_string())
        };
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
                    .child(SectionHeader::new("Puertos"))
                    .when_some(label, |this, label| {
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
            .when(self.enabled, |header| {
                header
                    .when(self.project.is_some(), |header| {
                        header.child(
                            button(
                                "ports-all",
                                icons::FILTER,
                                if self.show_all {
                                    "Ver solo los del proyecto"
                                } else {
                                    "Ver todos los puertos"
                                },
                            )
                            .when(self.show_all, |button| button.tone(Tone::Accent))
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.toggle_all(cx)).ok();
                            }),
                        )
                    })
                    .child(
                        button("ports-refresh", icons::RESTART, "Refrescar").on_click(
                            |_, window, cx| window.dispatch_action(Box::new(RefreshPorts), cx),
                        ),
                    )
            })
            .into_any_element()
    }

    /// Barra de confirmación del cierre de un proceso.
    fn render_confirm(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let Confirm::Kill { label, pid, .. } = self.confirm.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let question = format!(
            "¿Cerrar «{label}» (PID {pid})? Se fuerza el cierre del proceso y de sus hijos; \
             lo que no haya guardado se pierde."
        );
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
                            Button::new("ports-confirm", "Cerrar proceso")
                                .danger()
                                .small()
                                .on_click(move |_, _, cx| {
                                    accept.update(cx, |this, cx| this.accept_confirm(cx)).ok();
                                }),
                        )
                        .child(
                            Button::new("ports-cancel", "Cancelar")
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
        if !self.enabled {
            return EmptyState::new(
                icons::PLUG_CONNECTED,
                "Puertos está desactivado",
                "Actívalo para ver los servidores que escuchan en este proyecto.",
            )
            .compact()
            .action(
                Button::new("ports-enable", "Activar en Ajustes")
                    .icon(icons::SETTINGS)
                    .on_click(|_, window, cx| {
                        window
                            .dispatch_action(Box::new(crate::actions::settings_section::Ports), cx);
                    }),
            )
            .into_any_element();
        }
        match &self.load {
            Load::Idle | Load::Loading => {
                return EmptyState::new(icons::LOADER, "Leyendo puertos…", "")
                    .compact()
                    .into_any_element();
            }
            Load::Unavailable(error) => {
                let this = cx.entity().downgrade();
                let retry_in = self.backoff.as_secs();
                let detail = if retry_in > 0 && *error != PortsError::Unsupported {
                    format!("{error}. Reintento automático en {retry_in} s.")
                } else {
                    error.to_string()
                };
                return EmptyState::new(icons::ALERT_CIRCLE, error_title(error), detail)
                    .compact()
                    .action(
                        Button::new("ports-retry", "Reintentar")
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
        if !self.showing_all() && crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            let this = cx.entity().downgrade();
            return EmptyState::new(
                icons::PLUG_CONNECTED,
                "No disponible en proyectos SSH",
                "Los puertos de la máquina remota no se leen; «Ver todos» muestra los locales.",
            )
            .compact()
            .action(
                Button::new("ports-show-all-ssh", "Ver todos")
                    .ghost()
                    .small()
                    .on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.toggle_all(cx)).ok();
                    }),
            )
            .into_any_element();
        }
        if self.rows.is_empty() {
            let this = cx.entity().downgrade();
            let all = self.showing_all();
            let (title, detail) = if all {
                (
                    "Sin puertos en escucha",
                    "Ningún proceso escucha en un puerto TCP.",
                )
            } else {
                (
                    "Sin puertos en este proyecto",
                    "Aparecen los que abran los procesos lanzados desde sus terminales o que \
                     trabajen en su carpeta.",
                )
            };
            return EmptyState::new(icons::PLUG_CONNECTED, title, detail)
                .compact()
                .when(!all, |state| {
                    state.action(
                        Button::new("ports-show-all", "Ver todos")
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
            "ports-rows",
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

    /// Etiqueta de la derecha: relé, proyecto ajeno en «todos» o distro WSL.
    fn row_pill(&self, row: &PortRow, cx: &Context<'_, Self>) -> Option<Pill> {
        if let Some(relay) = row.relay {
            return Some(Pill::new(relay, Tone::Neutral));
        }
        let wsl = || {
            row.distro
                .as_ref()
                .map(|distro| Pill::new(format!("WSL · {distro}"), Tone::Info))
        };
        let Some(owner) = row.owner else {
            return wsl();
        };
        if !self.showing_all() || Some(owner.project) == self.project {
            return wsl();
        }
        let name = self
            .model
            .read(cx)
            .workspace
            .project(owner.project)?
            .name
            .clone();
        Some(Pill::new(name, Tone::Neutral))
    }

    fn render_row(&self, index: usize, focused: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let key = row.key();
        let selected = self.cursor.as_deref() == Some(key.as_str());
        let busy = self.busy.contains(&key);
        let ours = row
            .owner
            .is_some_and(|owner| Some(owner.project) == self.project);
        let detail = format!(
            "{} · PID {} · {}",
            row.name,
            row.entry.pid,
            row.entry.address_label()
        );
        let trailing = div()
            .flex()
            .items_center()
            .gap(theme::metrics(cx).spacing_xxs())
            .children(self.row_pill(&row, cx))
            .when(busy, |this| this.child(StatusDot::new(TabStatus::Working)));
        let this = cx.entity().downgrade();
        let click = this.clone();
        let click_key = key.clone();
        let click_row = row.clone();
        let list_row = ListRow::new(
            SharedString::from(format!("ports-row-{index}")),
            format!(":{}", row.entry.port),
        )
        .icon(icons::PLUG_CONNECTED)
        .detail(detail)
        .emphasis(ours)
        .dimmed(row.relay.is_some())
        .selected(selected)
        .focused(selected && focused)
        .trailing(trailing)
        .actions(self.render_row_actions(index, &row, cx))
        .on_click(move |event: &ClickEvent, window, cx| {
            click
                .update(cx, |this, cx| {
                    this.select(click_key.clone(), cx);
                    if event.click_count() == 2 {
                        this.run(click_row.clone(), RowAction::Open, window, cx);
                    }
                })
                .ok();
        });
        div()
            .id(("ports-item", index))
            .child(list_row)
            .context_menu(move |popup, _, _| menu::build(popup, this.clone(), row.clone()))
            .into_any_element()
    }

    /// Botones de hover: abrir en el navegador y cerrar el proceso.
    fn render_row_actions(
        &self,
        index: usize,
        row: &PortRow,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let button = |name: &str, icon: &'static str, tooltip: &'static str, action: RowAction| {
            let this = this.clone();
            let row = row.clone();
            IconButton::new(SharedString::from(format!("ports-{name}-{index}")), icon)
                .size(ControlSize::Xs)
                .icon_size(IconSize::Sm)
                .tooltip(tooltip)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.run(row.clone(), action, window, cx))
                        .ok();
                })
        };
        div()
            .flex()
            .items_center()
            .child(button(
                "open",
                icons::EXTERNAL_LINK,
                "Abrir en el navegador",
                RowAction::Open,
            ))
            .when(row.killable(), |actions| {
                actions.child(button(
                    "kill",
                    icons::CIRCLE_X,
                    "Cerrar el proceso…",
                    RowAction::Kill,
                ))
            })
            .into_any_element()
    }
}

impl Render for PortsView {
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
            .id("ports")
            .key_context(PORTS_CONTEXT)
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
            .on_action(cx.listener(|this, _: &nav::Escape, _, cx| this.escape(cx)))
            .child(self.render_header(cx))
            .children(confirm)
            .child(self.render_body(cx))
            .children(keyboard_menu)
    }
}
