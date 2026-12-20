//! Pintado de la sidebar: cabecera (añadir proyecto y filtro) y filas.

use axf_agents::AgentState;
use axf_ui::components::PopupMenuExt as _;
use axf_ui::components::{
    ControlSize, Icon, IconButton, IconSize, ListRow, SectionHeader, StatusDot, with_hand,
};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _, Size as KitSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};

use super::SidebarView;
use super::agent_card::AgentCard;
use super::rows::{SidebarFilter, SidebarRow};
use super::shell_card::ShellCard;
use crate::actions::{self, AddProject, RenameTab};
use crate::model::CloseTarget;
use crate::tab_info;

impl SidebarView {
    pub(super) fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let counts = self.filter_counts(cx);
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
                    .child(SectionHeader::new("Proyectos")),
            )
            .child(
                IconButton::new("sidebar-add-project", icons::FOLDER_PLUS)
                    .size(ControlSize::Sm)
                    .icon_size(IconSize::Md)
                    .tooltip(crate::titlebar::tooltip(
                        "Añadir proyecto…",
                        "project.add",
                        cx,
                    ))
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .children(FILTERS.iter().zip(counts).map(|((filter, label), count)| {
                        let filter = *filter;
                        let on = self.filter == filter;
                        let this = this.clone();
                        div()
                            .id(SharedString::from(format!("sidebar-filter-{label}")))
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_xs())
                            .h(metrics.control_height_sm())
                            .px(metrics.spacing_sm())
                            .rounded(metrics.radius_full())
                            .border_1()
                            .border_color(if on { ui.accent_muted } else { ui.divider })
                            .when(on, |this| this.bg(ui.accent_soft))
                            .cursor_pointer()
                            .hover(move |this| {
                                this.bg(if on { ui.accent_soft } else { ui.ghost_hover })
                            })
                            .text_size(metrics.text_sm())
                            .text_color(if on { ui.text } else { ui.muted })
                            .child(*label)
                            .child(
                                div()
                                    .text_size(metrics.palette_meta_size())
                                    .text_color(if on { ui.muted } else { ui.subtle })
                                    .child(count.to_string()),
                            )
                            .on_click(move |_, _, cx| {
                                this.update(cx, |sidebar, cx| sidebar.set_filter(filter, cx))
                                    .ok();
                            })
                    })),
            )
            .into_any_element()
    }

    /// Terminales por filtro, sin aplicar ninguno: Todo, Agentes, Shells.
    fn filter_counts(&self, cx: &App) -> [usize; 3] {
        let model = self.model.read(cx);
        let (mut all, mut agents) = (0, 0);
        for (tab, data) in model.workspace.tabs() {
            all += 1;
            if tab_info::entry(model, tab, data, cx).agent.is_some() {
                agents += 1;
            }
        }
        [all, agents, all - agents]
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
                let id = format!("tab-row-{}", tab.get());
                let icon = tab_info::icon(entry);
                let activate = self.model.clone();
                let close = self.model.clone();
                let on_click = move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                    activate.update(cx, |model, cx| model.activate_tab(tab, window, cx));
                    // Doble clic: renombrar la terminal (ya enfocada).
                    if event.click_count() == 2 {
                        window.dispatch_action(Box::new(RenameTab), cx);
                    }
                };
                let on_close = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    close.update(cx, |model, cx| {
                        model.request_close(CloseTarget::Tab(tab), window, cx)
                    });
                };
                let changes = self
                    .model
                    .read(cx)
                    .agent_changes(tab)
                    .map(|changes| (changes.total(), changes.files()));
                let show_changes = self.model.clone();
                match entry.agent.clone() {
                    Some(agent) => AgentCard::new(id, icon, entry.clone(), agent)
                        .changes(changes, move |_, _, cx| {
                            show_changes.update(cx, |model, cx| model.show_agent_changes(tab, cx));
                        })
                        .selected(*active)
                        .focused(keyboard)
                        .on_click(on_click)
                        .on_close(on_close)
                        .into_any_element(),
                    None => ShellCard::new(id, icon, entry.clone())
                        .selected(*active)
                        .focused(keyboard)
                        .on_click(on_click)
                        .on_close(on_close)
                        .into_any_element(),
                }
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
            icon,
            current,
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
        let remove = self.model.clone();
        // Un proyecto sin terminales no tiene nada que desplegar ni contar:
        // sin chevron ni «0», y una pista en su lugar.
        let empty = *count == 0;
        // Plegado, solo avisa lo que pide mirar: un agente inactivo o parado
        // ya se ve al desplegar.
        let urgent =
            urgent.filter(|state| !matches!(state, AgentState::Idle | AgentState::Stopped));
        let trailing = match urgent.filter(|_| !*expanded) {
            Some(state) => StatusDot::new(tab_info::agent_status(state))
                .plain()
                .into_any_element(),
            None if empty => div().into_any_element(),
            None => div()
                .min_w(metrics.control_height_xs())
                .px(metrics.spacing_xs())
                .rounded(metrics.radius_full())
                .bg(ui.ghost_hover)
                .flex()
                .justify_center()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.muted)
                .child(count.to_string())
                .into_any_element(),
        };
        // Rama git (si está activada) y host remoto, en ese orden.
        let branch = self.model.read(cx).git_branch(project);
        let detail = match (&branch, host) {
            (Some(branch), Some(host)) => Some(format!("{branch} · {host}")),
            (Some(branch), None) => Some(branch.clone()),
            (None, Some(host)) => Some(host.clone()),
            (None, None) => None,
        };
        ListRow::new(format!("project-{}", project.get()), name.clone())
            .disclosure((!empty).then_some(*expanded))
            .disclosure_lane(true)
            .emphasis(true)
            // El proyecto actual lo marca su bloque, no la cabecera.
            .dimmed(!*current)
            .icon(icon)
            .when_some(detail, |row, detail| row.detail(detail))
            .detail_icon(branch.is_some().then_some(icons::BRANCH))
            .when(empty && host.is_none() && branch.is_none(), |row| {
                row.detail("Sin terminales")
            })
            .focused(keyboard)
            .focus_fill(true)
            .trailing(trailing)
            .actions(
                div().flex().gap(metrics.spacing_xxs()).child(
                    IconButton::new(format!("project-remove-{}", project.get()), icons::CLOSE)
                        .size(ControlSize::Xs)
                        .icon_size(IconSize::Xs)
                        .tooltip("Quitar proyecto y cerrar sus terminales")
                        .on_click(move |_, window, cx| {
                            remove.update(cx, |model, cx| {
                                model.request_close(CloseTarget::Project(project), window, cx);
                            });
                        }),
                ),
            )
            .on_toggle(move |_, _, cx| {
                toggle.update(cx, |model, cx| model.toggle_project(project, cx));
            })
            .on_click(move |_, window, cx| {
                click.update(cx, |model, cx| model.press_project(project, window, cx));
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
                "Ábrelo desde el pie de la barra o desde la paleta de comandos.",
            ),
            SidebarFilter::Shells => (
                icons::TERMINAL,
                "No hay shells abiertas",
                "Abre una desde el pie de la barra o con Nueva terminal.",
            ),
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
                    .text_size(metrics.text_md())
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

/// Filtros de la cabecera, en orden.
const FILTERS: [(SidebarFilter, &str); 3] = [
    (SidebarFilter::All, "Todo"),
    (SidebarFilter::Agents, "Agentes"),
    (SidebarFilter::Shells, "Shells"),
];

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
    .dropdown_menu_with_anchor(Anchor::TopRight, |menu, _, cx| {
        let menu = menu.entry(
            actions::menu_entry("project.add", cx)
                .label("Carpeta local…")
                .icon(icons::FOLDER),
        );
        let menu = if cfg!(windows) {
            menu.entry(actions::menu_entry("project.add_wsl", cx).label("Carpeta de WSL…"))
        } else {
            menu
        };
        menu.entry(actions::menu_entry("project.add_ssh", cx).label("Carpeta por SSH…"))
    })
}
