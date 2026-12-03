//! Pintado de la sidebar: cabecera con resumen de agentes, filas y pie.

use axf_agents::AgentState;
use axf_ui::components::{
    ControlSize, Icon, IconButton, IconSize, ListRow, SegmentedControl, StatusDot, with_hand,
};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _, Size as KitSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};

use super::SidebarView;
use super::agent_card::AgentCard;
use super::rows::{SidebarFilter, SidebarRow, summarize};
use crate::actions::{AddProject, AddWslProject};
use crate::tab_info;

/// Etiqueta corta de un estado en el resumen.
fn summary_label(state: AgentState, count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    match state {
        AgentState::NeedsAttention => format!("{count} esperando"),
        AgentState::Working => format!("{count} trabajando"),
        AgentState::Error => format!("{count} con error"),
        AgentState::Finished => format!("{count} listo{plural}"),
        AgentState::Idle => format!("{count} inactivo{plural}"),
        AgentState::Stopped => format!("{count} detenido{plural}"),
    }
}

impl SidebarView {
    pub(super) fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let selected = match self.filter {
            SidebarFilter::All => 0,
            SidebarFilter::Agents => 1,
            SidebarFilter::Shells => 2,
        };
        let this = cx.entity().downgrade();

        let title = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_sm())
            .child(
                div()
                    .flex_1()
                    .pl(metrics.spacing_xs())
                    .text_size(metrics.palette_meta_size())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.subtle)
                    .child("PROYECTOS"),
            )
            .child(
                IconButton::new("sidebar-add-project", icons::FOLDER_PLUS)
                    .size(ControlSize::Sm)
                    .icon_size(IconSize::Md)
                    .tooltip("Añadir carpeta local")
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(AddProject), cx)),
            )
            .child(add_project_menu(metrics));

        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_sm())
            .pt(metrics.spacing_xs())
            .pb(metrics.spacing_sm())
            .child(title)
            .children(self.render_summary(cx))
            .child(
                SegmentedControl::new("sidebar-filter")
                    .options(["Todo", "Agentes", "Shells"])
                    .selected(selected)
                    .size(ControlSize::Sm)
                    .full_width()
                    .on_select(move |index, _, cx| {
                        let filter = match index {
                            1 => SidebarFilter::Agents,
                            2 => SidebarFilter::Shells,
                            _ => SidebarFilter::All,
                        };
                        this.update(cx, |sidebar, cx| sidebar.set_filter(filter, cx))
                            .ok();
                    }),
            )
            .into_any_element()
    }

    /// Chips con el recuento de agentes por estado; un clic filtra por
    /// agentes y salta a la primera pestaña de ese estado.
    fn render_summary(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let summary = summarize(&self.all_entries(cx));
        if summary.is_empty() {
            return None;
        }
        let chips = summary.into_iter().map(|(state, count, tab)| {
            let status = tab_info::agent_status(state);
            let tone = status.color(ui);
            let model = self.model.clone();
            let this = cx.entity().downgrade();
            div()
                .id(SharedString::from(format!(
                    "agent-summary-{}",
                    state.label()
                )))
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .h(metrics.control_height_xs())
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_full())
                .bg(tone.opacity(0.12))
                .border_1()
                .border_color(tone.opacity(0.25))
                .cursor_pointer()
                .hover(move |this| this.bg(tone.opacity(0.22)))
                .text_size(metrics.palette_meta_size())
                .text_color(ui.text)
                .child(StatusDot::new(status))
                .child(summary_label(state, count))
                .on_click(move |_, window, cx| {
                    this.update(cx, |sidebar, cx| {
                        sidebar.set_filter(SidebarFilter::Agents, cx)
                    })
                    .ok();
                    model.update(cx, |model, cx| model.activate_tab(tab, window, cx));
                })
        });
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(metrics.spacing_xs())
                .children(chips)
                .into_any_element(),
        )
    }

    pub(super) fn render_row(
        &self,
        row: &SidebarRow,
        list_focused: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let keyboard = list_focused && self.cursor == Some(row.key());
        match row {
            SidebarRow::Project { .. } => self.render_project(row, keyboard, cx),
            SidebarRow::Tab { entry, active, .. } => {
                let tab = entry.tab;
                let icon = tab_info::icon(entry);
                let activate = self.model.clone();
                let close = self.model.clone();
                if let Some(agent) = entry.agent.clone() {
                    return AgentCard::new(
                        format!("tab-row-{}", tab.get()),
                        entry.title.clone(),
                        icon,
                        agent,
                    )
                    .selected(*active)
                    .focused(keyboard)
                    .on_click(move |_, window, cx| {
                        activate.update(cx, |model, cx| model.activate_tab(tab, window, cx));
                    })
                    .on_close(move |_, window, cx| {
                        close.update(cx, |model, cx| model.close_tab(tab, window, cx));
                    })
                    .into_any_element();
                }
                let status = tab_info::status(entry);
                ListRow::new(format!("tab-row-{}", tab.get()), entry.title.clone())
                    .indent(1)
                    .icon(icon)
                    .when_some(entry.cwd.clone(), |row, cwd| row.detail(cwd))
                    .selected(*active)
                    .focused(keyboard)
                    .dimmed(entry.exited)
                    .when_some(status, |row, status| row.trailing(StatusDot::new(status)))
                    .actions(
                        IconButton::new(format!("tab-row-close-{}", tab.get()), icons::CLOSE)
                            .size(ControlSize::Xs)
                            .icon_size(IconSize::Xs)
                            .tooltip("Cerrar terminal")
                            .on_click(move |_, window, cx| {
                                close.update(cx, |model, cx| model.close_tab(tab, window, cx));
                            }),
                    )
                    .on_click(move |_, window, cx| {
                        activate.update(cx, |model, cx| model.activate_tab(tab, window, cx));
                    })
                    .into_any_element()
            }
        }
    }

    fn render_project(
        &self,
        row: &SidebarRow,
        keyboard: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let SidebarRow::Project {
            id,
            name,
            host,
            expanded,
            count,
            urgent,
        } = row
        else {
            return div().into_any_element();
        };
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let project = *id;
        let toggle = self.model.clone();
        let click = self.model.clone();
        let add = self.model.clone();
        let remove = self.model.clone();
        let trailing = match urgent.filter(|_| !*expanded) {
            Some(state) => StatusDot::new(tab_info::agent_status(state)).into_any_element(),
            None => div()
                .min_w(metrics.control_height_xs())
                .px(metrics.spacing_xs())
                .rounded(metrics.radius_full())
                .bg(ui.text.opacity(0.07))
                .flex()
                .justify_center()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.muted)
                .child(count.to_string())
                .into_any_element(),
        };
        ListRow::new(format!("project-{}", project.get()), name.clone())
            .disclosure(Some(*expanded))
            .emphasis(true)
            .icon(if host.is_some() {
                icons::BRAND_LINUX
            } else {
                icons::FOLDER
            })
            .when_some(host.clone(), |row, host| row.detail(host))
            .focused(keyboard)
            .trailing(trailing)
            .actions(
                div()
                    .flex()
                    .gap(metrics.spacing_xxs())
                    .child(
                        IconButton::new(format!("project-new-{}", project.get()), icons::PLUS)
                            .size(ControlSize::Xs)
                            .icon_size(IconSize::Xs)
                            .tooltip("Nueva terminal en el proyecto")
                            .on_click(move |_, window, cx| {
                                add.update(cx, |model, cx| {
                                    model.new_tab(Some(project), None, None, window, cx);
                                });
                            }),
                    )
                    .child(
                        IconButton::new(format!("project-remove-{}", project.get()), icons::CLOSE)
                            .size(ControlSize::Xs)
                            .icon_size(IconSize::Xs)
                            .tooltip("Quitar proyecto (cierra sus terminales)")
                            .on_click(move |_, window, cx| {
                                remove.update(cx, |model, cx| {
                                    model.remove_project(project, window, cx);
                                });
                            }),
                    ),
            )
            .on_toggle(move |_, _, cx| {
                toggle.update(cx, |model, cx| model.toggle_project(project, cx));
            })
            .on_click(move |_, _, cx| {
                click.update(cx, |model, cx| model.toggle_project(project, cx));
            })
            .into_any_element()
    }

    pub(super) fn render_empty(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (icon, title, text) = match self.filter {
            SidebarFilter::Agents => (
                icons::SPARKLES,
                "Ningún agente activo",
                "Abre claude, opencode, copilot, gemini, codex o agy en una terminal.",
            ),
            SidebarFilter::Shells => (icons::TERMINAL, "No hay shells abiertas", ""),
            SidebarFilter::All => (
                icons::FOLDER_PLUS,
                "Sin proyectos",
                "Añade una carpeta para agrupar sus terminales.",
            ),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_md())
            .py(metrics.spacing_xl())
            .text_center()
            .child(Icon::new(icon).size(IconSize::Lg).color(ui.subtle))
            .child(
                div()
                    .text_size(metrics.font_size * 0.875)
                    .text_color(ui.muted)
                    .child(title),
            )
            .when(!text.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.subtle)
                        .child(text),
                )
            })
            .into_any_element()
    }
}

/// Chevron estrecho pegado al botón de carpeta: despliega las opciones de
/// nuevo proyecto (local y, en Windows, WSL). Tiene su propio hover.
fn add_project_menu(metrics: UiMetrics) -> impl IntoElement {
    with_hand(
        KitButton::new("sidebar-add-project-menu")
            .icon(
                KitIcon::default()
                    .path(icons::CHEVRON_DOWN)
                    .with_size(KitSize::XSmall),
            )
            .ghost()
            .small()
            .accessibility_label("Opciones de nuevo proyecto")
            .tooltip("Más opciones de proyecto")
            .w(metrics.icon_lg())
            .px_0(),
    )
    .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, _| {
        let menu = menu.menu("Carpeta local…", Box::new(AddProject));
        if cfg!(windows) {
            menu.menu("Carpeta de WSL…", Box::new(AddWslProject))
        } else {
            menu
        }
    })
}
