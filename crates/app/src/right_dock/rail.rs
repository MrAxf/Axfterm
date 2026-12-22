//! Raíl de iconos del panel derecho, siempre visible en el borde de la
//! ventana: el toggle del panel arriba, una entrada por sección (en el orden
//! del usuario, reordenable arrastrando) debajo y los ajustes al pie.
//!
//! La sección abierta es un botón-tarjeta con borde y halo de acento, como
//! el proyecto actual en la sidebar. Cada sección puede llevar un aviso que
//! se ve con el panel cerrado: Git, el número de cambios; Contenedores, un
//! punto si alguno del proyecto se ha caído.

use axf_ui::components::{Icon, IconSize, key_tooltip};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, DragMoveEvent, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::reorder::DockPanelDrag;
use super::{DockPanel, RightDockView};
use crate::actions::{OpenSettings, ToggleDock};
use crate::panes::drag::DragGhost;

/// Aviso sobre el icono de una sección.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RailBadge {
    /// Número de cambios (Git).
    Count(usize),
    /// Algo se ha caído (Contenedores).
    Alert,
}

/// Botón cuadrado del raíl: tarjeta con halo si está activo.
fn rail_button(
    id: impl Into<SharedString>,
    icon: &'static str,
    label: &str,
    command: &str,
    active: bool,
    badge: Option<RailBadge>,
    cx: &App,
) -> Stateful<axf_ui::gpui::Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let keys = crate::titlebar::shortcut(command, cx).map(SharedString::from);
    let badge = badge.map(|badge| {
        let ring = div()
            .absolute()
            .border_2()
            .border_color(ui.chrome)
            .rounded(metrics.radius_full());
        match badge {
            // Esquina inferior derecha, pequeña para no tapar el icono. El
            // alto sale del texto (línea = tamaño de letra): con el borde
            // dentro, un alto fijo recorta el número.
            RailBadge::Count(count) => ring
                .bottom(-metrics.spacing_xxs())
                .right(-metrics.spacing_xs())
                .flex()
                .items_center()
                .justify_center()
                .min_w(metrics.text_xs())
                .px(metrics.spacing_xxs())
                .whitespace_nowrap()
                .bg(ui.git_modified)
                .text_color(ui.background)
                .text_size(metrics.text_xs() * 0.75)
                .line_height(metrics.text_xs() * 0.8)
                .font_weight(FontWeight::BOLD)
                .child(if count > 99 {
                    "99+".to_owned()
                } else {
                    count.to_string()
                }),
            RailBadge::Alert => ring
                .top(-metrics.spacing_xxs())
                .right(-metrics.spacing_xxs())
                .size(metrics.status_dot() + metrics.hairline() * 4.0)
                .bg(ui.danger),
        }
    });
    div()
        .id(id.into())
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(metrics.rail_button())
        .rounded(metrics.radius_md())
        .border_1()
        .border_color(if active {
            ui.accent_muted
        } else {
            axf_ui::gpui::transparent_black()
        })
        .cursor_pointer()
        .when(active, |this| {
            this.bg(ui.ghost_hover)
                .shadow(vec![metrics.focus_glow(ui.glow)])
        })
        .hover(move |this| this.bg(ui.ghost_hover))
        .active(move |this| this.bg(ui.ghost_active))
        .tooltip(key_tooltip(label.to_owned(), keys))
        .child(
            Icon::new(icon)
                .size(IconSize::Md)
                .color(if active { ui.accent } else { ui.muted }),
        )
        .children(badge)
}

impl RightDockView {
    /// Aviso de una sección en el proyecto actual.
    fn rail_badge(&self, panel: DockPanel, cx: &App) -> Option<RailBadge> {
        let model = self.model.read(cx);
        let project = model.workspace.current_project()?;
        match panel {
            DockPanel::Git => {
                let count = model.git_decorations(project)?.changed_count();
                (count > 0).then_some(RailBadge::Count(count))
            }
            DockPanel::Containers => self
                .containers
                .read(cx)
                .has_failing()
                .then_some(RailBadge::Alert),
            DockPanel::Explorer | DockPanel::Ports => None,
        }
    }

    /// Pinta el raíl. `active` es la sección abierta (si el panel lo está).
    pub(super) fn render_rail(
        &self,
        active: Option<DockPanel>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let open = active.is_some();

        let toggle = rail_button(
            "dock-toggle",
            if open {
                icons::DOCK_COLLAPSE
            } else {
                icons::DOCK_EXPAND
            },
            if open {
                "Ocultar panel derecho"
            } else {
                "Mostrar panel derecho"
            },
            "dock.toggle",
            false,
            None,
            cx,
        )
        .on_click(|_: &ClickEvent, window: &mut Window, cx: &mut App| {
            window.dispatch_action(Box::new(ToggleDock), cx)
        });

        let order = self.model.read(cx).dock_order();
        let dragging = cx.has_active_drag();
        let sections: Vec<AnyElement> = order
            .into_iter()
            .enumerate()
            .map(|(index, panel)| {
                let &(_, id, icon, label, command) = panel.entry();
                let is_active = active == Some(panel);
                let badge = self.rail_badge(panel, cx);
                let this = cx.entity().downgrade();
                let marker = self
                    .rail_drop
                    .filter(|target| target.anchor == panel && dragging)
                    .map(|target| {
                        div()
                            .absolute()
                            .left(metrics.spacing_xs())
                            .right(metrics.spacing_xs())
                            .h(metrics.tab_insert_width())
                            .rounded(metrics.radius_full())
                            .bg(ui.accent)
                            .when(target.after, |this| this.bottom(-metrics.spacing_xxs()))
                            .when(!target.after, |this| this.top(-metrics.spacing_xxs()))
                    });
                let drag = DockPanelDrag {
                    panel,
                    label: label.into(),
                    icon,
                };
                div()
                    .id(("dock-rail", index))
                    .relative()
                    .flex()
                    .justify_center()
                    .w_full()
                    .child(
                        rail_button(
                            format!("dock-{id}"),
                            icon,
                            label,
                            command,
                            is_active,
                            badge,
                            cx,
                        )
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.rail_select(panel, cx)).ok();
                        }),
                    )
                    .children(marker)
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.new(|_| DragGhost::new(drag.label.clone(), drag.icon))
                    })
                    .on_drag_move(cx.listener(
                        move |this, event: &DragMoveEvent<DockPanelDrag>, _, cx| {
                            this.hover_rail(event, panel, cx);
                        },
                    ))
                    .into_any_element()
            })
            .collect();

        let settings = rail_button(
            "dock-settings",
            icons::SETTINGS,
            "Ajustes",
            "settings.open",
            false,
            None,
            cx,
        )
        .on_click(|_: &ClickEvent, window: &mut Window, cx: &mut App| {
            window.dispatch_action(Box::new(OpenSettings), cx)
        });

        div()
            .flex()
            .flex_col()
            .items_center()
            .flex_shrink_0()
            .h_full()
            .w(metrics.rail_width())
            .py(metrics.spacing_xs())
            .gap(metrics.spacing_xs())
            .child(toggle)
            .child(
                div()
                    .w(metrics.rail_button() * 0.55)
                    .h(metrics.hairline())
                    .bg(ui.divider),
            )
            .child(
                div()
                    .id("dock-rail-sections")
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .gap(metrics.spacing_xs())
                    .on_drag_move(cx.listener(
                        |this, event: &DragMoveEvent<DockPanelDrag>, _, cx| {
                            this.leave_rail(event, cx);
                        },
                    ))
                    .on_drop(cx.listener(|this, drag: &DockPanelDrag, _, cx| {
                        this.drop_rail(drag.panel, cx);
                    }))
                    .children(sections),
            )
            .child(div().flex_1())
            .child(settings)
            .into_any_element()
    }
}
