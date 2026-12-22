//! Tira de pestañas de un panel: pestañas arrastrables con su ficha al pasar
//! el ratón, y `+ | ⌄` con el lanzador (perfiles y agentes, en este panel)
//! más las acciones del panel.

use axf_ui::components::{IconButton, IconSize, MenuEntry, PopupMenuExt as _, TabView, with_hand};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::base::Selectable as _;
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::{ContextMenuExt as _, PopupMenu};
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _, Size as KitSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnchoredPositionMode, AnyElement, App, AppContext as _, Context, DragMoveEvent, Entity,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    point, px,
};
use axf_ui::{icons, theme};
use axf_workspace::{PaneId, ProjectId, TabId};

use super::drag::{DragGhost, TabDrag};
use super::pane::PaneView;
use super::tab_geometry::ScrollDir;
use super::tab_scroll::OverflowState;
use crate::actions::RenameTab;
use crate::launcher::{LauncherEvent, LauncherPopover};
use crate::model::{AppModel, CloseTarget};
use crate::tab_info;

impl PaneView {
    pub(super) fn render_tab_strip(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let pane_id = self.pane;
        let model = self.model.read(cx);
        let Some(pane) = model.workspace.pane(pane_id) else {
            return div().into_any_element();
        };
        let pane_focused = self.keyboard;
        let new_tab_tooltip = crate::titlebar::tooltip("Nueva terminal", "tab.new", cx);
        let entries: Vec<_> = pane
            .tabs
            .iter()
            .filter_map(|tab| {
                let data = model.workspace.tab(*tab)?;
                let changes = model
                    .agent_changes(*tab)
                    .map(|changes| changes.total())
                    .map(|stat| (stat.added, stat.removed));
                Some((
                    tab_info::entry(model, *tab, data, cx),
                    data.custom_title,
                    data.project_id,
                    changes,
                ))
            })
            .collect();
        let active = pane.active;
        let alone = pane.tabs.len() <= 1;
        let active_index = active.and_then(|tab| pane.tabs.iter().position(|id| *id == tab));
        // El desplegable abre lo mismo que el pie de la sidebar, en este
        // panel: perfiles y agentes del proyecto de sus pestañas.
        let project = entries
            .first()
            .map(|(_, _, project, _)| *project)
            .or_else(|| model.workspace.current_project());

        self.reveal_active(active, active_index, cx);

        let mut tabs = Vec::with_capacity(entries.len());
        let this = cx.entity().downgrade();
        for (entry, custom_title, project, changes) in entries {
            let tab = entry.tab;
            let peek = self.tab_peek_overlay(project, &entry, cx);
            let icon = tab_info::icon(&entry);
            let status = tab_info::status(&entry);
            let is_active = active == Some(tab);
            let title: SharedString = entry.title.clone().into();
            let drag = TabDrag {
                tab,
                title: title.clone(),
                icon,
            };
            let activate = self.model.clone();
            let close = self.model.clone();
            let middle = self.model.clone();
            let menu_model = self.model.clone();
            let dragged = this.clone();
            tabs.push(
                div()
                    .id(("tab", tab.get()))
                    .relative()
                    .flex_shrink_0()
                    .on_drag(drag, move |drag, _, _, cx| {
                        let _ = dragged.update(cx, |this, cx| this.hide_tab_peek(cx));
                        cx.new(|_| DragGhost::tab(drag))
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        this.hover_tab(tab, *hovered, cx);
                    }))
                    .rounded(metrics.radius_md())
                    .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                        middle.update(cx, |model, cx| {
                            model.request_close(CloseTarget::Tab(tab), window, cx)
                        });
                    })
                    .child(
                        TabView::new(format!("tab-view-{}", tab.get()), title)
                            .icon(icon)
                            .active(is_active)
                            .focused(is_active && pane_focused)
                            .status(status)
                            .changes(changes)
                            .detail_on_hover()
                            .on_click(move |event, window, cx| {
                                activate
                                    .update(cx, |model, cx| model.activate_tab(tab, window, cx));
                                // Doble clic: renombrar la pestaña (ya enfocada).
                                if event.click_count() == 2 {
                                    window.dispatch_action(Box::new(RenameTab), cx);
                                }
                            })
                            .on_close(move |_, window, cx| {
                                close.update(cx, |model, cx| {
                                    model.request_close(CloseTarget::Tab(tab), window, cx)
                                });
                            }),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.hide_tab_peek(cx)),
                    )
                    .context_menu(move |menu, _, cx| {
                        tab_context_menu(menu, &menu_model, tab, pane_id, custom_title, alone, cx)
                    })
                    .children(peek)
                    .into_any_element(),
            );
        }

        let strip = div()
            .id(("tab-strip", pane_id.get()))
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .size_full()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .children(tabs)
            // Hueco tras la última pestaña: espacio para soltar al final.
            .child(div().flex_1().min_w(metrics.spacing_xl()).h_full());

        // Viewport relativo: el indicador de inserción flota encima sin
        // aportar tamaño al contenido scrollable.
        let viewport = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(strip)
            .children(self.render_insert_marker(cx));

        // Zona de pestañas: flechas + viewport. Recibe el arrastre (hueco y
        // auto-scroll) y el soltado; repinta si el layout cambia el overflow.
        let overflow = OverflowState::of(&self.scroll);
        let probe = self.scroll.clone();
        let entity = cx.entity_id();
        let zone = div()
            .id(("tab-zone", pane_id.get()))
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h_full()
            .when(overflow.overflow, |this| {
                this.child(self.render_scroll_arrow(ScrollDir::Start, overflow, cx))
            })
            .child(viewport)
            .when(overflow.overflow, |this| {
                this.child(self.render_scroll_arrow(ScrollDir::End, overflow, cx))
            })
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<TabDrag>, _, cx| {
                this.on_tab_drag_move(event, cx);
            }))
            .on_drop(cx.listener(|this, drag: &TabDrag, window, cx| {
                this.drop_on_strip(drag, window, cx);
            }))
            .on_prepaint(move |_, _, cx| {
                if OverflowState::of(&probe) != overflow {
                    cx.notify(entity);
                }
            });

        // `+ | ⌄`: el mismo par que «añadir proyecto» en la sidebar.
        let new_tab = self.model.clone();
        let launcher_open = self.launcher.is_some();
        let launcher = self.launcher.as_ref().map(|launcher| launcher.view.clone());
        let actions = div()
            .relative()
            .flex()
            .items_center()
            .flex_shrink_0()
            .px(metrics.spacing_xs())
            .child(
                IconButton::new(format!("pane-new-{}", pane_id.get()), icons::PLUS)
                    .size_px(metrics.control_height_xs())
                    .icon_size(IconSize::Sm)
                    .tooltip(new_tab_tooltip)
                    .on_click(move |_, window, cx| {
                        new_tab.update(cx, |model, cx| {
                            model.new_tab(None, None, Some(pane_id), window, cx);
                        });
                    }),
            )
            .child(
                with_hand(
                    KitButton::new(SharedString::from(format!("pane-menu-{}", pane_id.get())))
                        .icon(
                            KitIcon::default()
                                .path(icons::CHEVRON_DOWN)
                                .with_size(KitSize::XSmall),
                        )
                        .ghost()
                        .xsmall()
                        .accessibility_label("Perfiles, agentes y panel")
                        .tooltip("Perfiles, agentes y panel")
                        .w(metrics.icon_lg())
                        .px_0(),
                )
                .when(launcher_open, |this| this.selected(true))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.launcher.is_some() {
                        this.close_launcher(window, cx);
                    } else if let Some(project) = project
                        && !crate::launcher::just_closed(this.launcher_closed_at)
                    {
                        this.open_launcher(project, window, cx);
                    }
                })),
            )
            .children(launcher.map(|view| {
                // Caja en la esquina inferior derecha del `⌄`: el lanzador
                // cuelga de ahí hacia abajo, alineado a la derecha.
                div().absolute().bottom_0().right_0().child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .position_mode(AnchoredPositionMode::Local)
                            .position(point(px(0.0), metrics.spacing_xs()))
                            .snap_to_window_with_margin(metrics.spacing_sm())
                            .child(view),
                    )
                    .with_priority(1),
                )
            }));

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(metrics.tab_height())
            .w_full()
            .pl(metrics.spacing_xs())
            .border_b_1()
            .border_color(ui.divider)
            .child(zone)
            .child(actions)
            .into_any_element()
    }
}

/// Lanzador abierto desde el `⌄` de la tira.
pub(super) struct PaneLauncher {
    view: Entity<LauncherPopover>,
    _subscription: Subscription,
}

impl PaneView {
    /// Abre el lanzador del panel (perfiles, agentes y acciones del panel).
    pub(super) fn open_launcher(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.hide_tab_peek(cx);
        let model = self.model.clone();
        let pane = self.pane;
        let view = cx.new(|cx| LauncherPopover::new(model, project, Some(pane), window, cx));
        let subscription =
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                LauncherEvent::Dismiss => this.close_launcher(window, cx),
                LauncherEvent::Done => {
                    this.launcher = None;
                    cx.notify();
                }
            });
        view.update(cx, |view, cx| view.focus_input(window, cx));
        self.launcher = Some(PaneLauncher {
            view,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Cierra el lanzador sin abrir nada; el foco vuelve al panel.
    fn close_launcher(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.launcher.take().is_some() {
            self.launcher_closed_at = Some(std::time::Instant::now());
            let pane = self.pane;
            self.model
                .update(cx, |model, cx| model.activate_pane(pane, window, cx));
            cx.notify();
        }
    }
}

/// Menú contextual de una pestaña. Cada entrada actúa sobre la pestaña
/// pulsada, no sobre la enfocada; el atajo que se muestra es el de la acción
/// equivalente sobre la pestaña activa.
fn tab_context_menu(
    menu: PopupMenu,
    model: &Entity<AppModel>,
    tab: TabId,
    pane: PaneId,
    custom_title: bool,
    alone: bool,
    cx: &App,
) -> PopupMenu {
    let rename = model.clone();
    let reset = model.clone();
    let close = model.clone();
    let others = model.clone();
    let all = model.clone();
    let keys = |id: &str| crate::titlebar::shortcut(id, cx);
    menu.entry(
        MenuEntry::new("Renombrar…")
            .icon(icons::RENAME)
            .keys_opt(keys("tab.rename"))
            .on_click(move |_, window, cx| {
                rename.update(cx, |model, cx| model.activate_tab(tab, window, cx));
                window.dispatch_action(Box::new(RenameTab), cx);
            }),
    )
    .entry(
        MenuEntry::new("Restaurar nombre")
            .icon(icons::RESTART)
            .disabled(!custom_title)
            .on_click(move |_, _, cx| {
                reset.update(cx, |model, cx| model.reset_tab_title(tab, cx));
            }),
    )
    .separator()
    .entry(
        MenuEntry::new("Cerrar")
            .icon(icons::CLOSE)
            .keys_opt(keys("tab.close"))
            .on_click(move |_, window, cx| {
                close.update(cx, |model, cx| {
                    model.request_close(CloseTarget::Tab(tab), window, cx)
                });
            }),
    )
    .entry(
        MenuEntry::new("Cerrar las demás")
            .icon(icons::CLOSE)
            .disabled(alone)
            .on_click(move |_, window, cx| {
                others.update(cx, |model, cx| {
                    model.request_close(CloseTarget::OtherTabs(tab), window, cx)
                });
            }),
    )
    .entry(
        MenuEntry::new("Cerrar todas")
            .icon(icons::CLOSE)
            .on_click(move |_, window, cx| {
                all.update(cx, |model, cx| {
                    model.request_close(CloseTarget::PaneTabs(pane), window, cx)
                });
            }),
    )
}
