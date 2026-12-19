//! Sidebar plegada: un raíl estrecho con el botón que la despliega, la lupa
//! que abre la paleta de comandos y un avatar por proyecto (su inicial), con
//! un aviso si alguno de sus agentes pide atención. Mismas medidas que el
//! raíl derecho.

use axf_agents::AgentState;
use axf_ui::components::{IconButton, IconSize, text_tooltip};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use crate::actions::{OpenPalette, ToggleSidebar};
use crate::model::AppModel;
use crate::titlebar;

/// Pinta el raíl.
pub(super) fn render(model: &Entity<AppModel>, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let button = |id: &'static str, icon: &'static str, label: &'static str, command: &str| {
        IconButton::new(id, icon)
            .size_px(metrics.rail_button())
            .icon_size(IconSize::Sm)
            .tooltip(titlebar::tooltip(label, command, cx))
            .aria_label(label)
    };
    let data = model.read(cx);
    let current = data.workspace.current_project();
    let avatars: Vec<AnyElement> = data
        .workspace
        .projects()
        .iter()
        .map(|project| {
            let id = project.id;
            let attention = data.workspace.tabs().any(|(tab, info)| {
                info.project_id == id && data.agents.state(tab) == Some(AgentState::NeedsAttention)
            });
            let is_current = current == Some(id);
            let initial: String = project
                .name
                .chars()
                .next()
                .map(|first| first.to_uppercase().collect())
                .unwrap_or_default();
            let press = model.clone();
            div()
                .id(SharedString::from(format!("rail-project-{}", id.get())))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(metrics.rail_button())
                .rounded(metrics.radius_md())
                .border_1()
                .border_color(if is_current {
                    ui.accent_muted
                } else {
                    ui.divider
                })
                .bg(ui.ghost_hover)
                .when(is_current, |this| {
                    this.shadow(vec![metrics.focus_glow(ui.glow)])
                })
                .cursor_pointer()
                .hover(move |this| this.bg(ui.ghost_active))
                .text_size(metrics.text_sm())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_current { ui.accent } else { ui.muted })
                .child(initial)
                .when(attention, |this| {
                    this.child(
                        div()
                            .absolute()
                            .top(-metrics.spacing_xxs())
                            .right(-metrics.spacing_xxs())
                            .size(metrics.status_dot())
                            .rounded(metrics.radius_full())
                            .bg(ui.warning),
                    )
                })
                .tooltip(text_tooltip(project.name.clone()))
                .on_click(move |_, window, cx| {
                    press.update(cx, |model, cx| model.press_project(id, window, cx));
                })
                .into_any_element()
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics.spacing_xxs())
        .size_full()
        .pt(metrics.spacing_xs())
        .child(
            button(
                "sidebar-expand",
                icons::SIDEBAR_EXPAND,
                "Mostrar barra lateral",
                "sidebar.toggle",
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx)),
        )
        .child(
            button(
                "sidebar-rail-search",
                icons::SEARCH,
                "Buscar",
                "palette.open",
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPalette), cx)),
        )
        .child(
            div()
                .w(metrics.rail_button() * 0.6)
                .my(metrics.spacing_xs())
                .h(metrics.hairline())
                .bg(ui.divider),
        )
        .child(
            div()
                .id("sidebar-rail-projects")
                .flex()
                .flex_col()
                .items_center()
                .gap(metrics.spacing_xs())
                .flex_1()
                .min_h_0()
                .w_full()
                .py(metrics.spacing_xxs())
                .overflow_y_scroll()
                .children(avatars),
        )
        .into_any_element()
}
