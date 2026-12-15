//! Tira de pestañas de un panel: pestañas arrastrables, `+` con menú de
//! perfiles, agentes y acciones del panel.

use axf_ui::components::{IconButton, IconSize, TabView};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::{
    ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem,
};
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, DragMoveEvent, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div,
};
use axf_ui::{icons, theme};
use axf_workspace::TabId;

use super::drag::{DragGhost, TabDrag};
use super::pane::PaneView;
use super::tab_geometry::ScrollDir;
use super::tab_scroll::OverflowState;
use crate::actions::{ClosePane, RenameTab, SplitDown, SplitRight};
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
                Some((tab_info::entry(model, *tab, data, cx), data.custom_title))
            })
            .collect();
        let active = pane.active;
        let active_index = active.and_then(|tab| pane.tabs.iter().position(|id| *id == tab));
        // Los hosts SSH van aparte, tras los perfiles del usuario.
        let profile_entry =
            |profile: &axf_config::Profile| (profile.id.clone(), profile.name.clone());
        let profiles: Vec<(axf_config::ProfileId, String)> =
            model.local_profiles().map(profile_entry).collect();
        let ssh_profiles: Vec<(axf_config::ProfileId, String)> =
            model.ssh_profiles().map(profile_entry).collect();
        let agents: Vec<(axf_agents::AgentKind, String, &'static str)> = model
            .agents
            .registry()
            .specs()
            .iter()
            .filter(|spec| spec.launchable)
            .map(|spec| {
                (
                    spec.id.clone(),
                    spec.label.clone(),
                    crate::icon_ids::agent(&spec.icon),
                )
            })
            .collect();

        self.reveal_active(active, active_index, cx);

        let mut tabs = Vec::with_capacity(entries.len());
        for (entry, custom_title) in entries {
            let tab = entry.tab;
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
            tabs.push(
                div()
                    .id(("tab", tab.get()))
                    .flex_shrink_0()
                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| DragGhost::tab(drag)))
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
                    .context_menu(move |menu, _, _| {
                        tab_context_menu(menu, &menu_model, tab, custom_title)
                    })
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

        let new_tab = self.model.clone();
        let menu_model = self.model.clone();
        let actions = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(metrics.spacing_xxs())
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
                KitButton::new(SharedString::from(format!("pane-menu-{}", pane_id.get())))
                    .icon(KitIcon::default().path(icons::CHEVRON_DOWN))
                    .ghost()
                    .xsmall()
                    .tooltip("Perfiles, agentes y divisiones")
                    .dropdown_menu(move |mut menu, _, _| {
                        let ssh_start = profiles.len();
                        let all = profiles.iter().chain(ssh_profiles.iter()).cloned();
                        for (index, (id, name)) in all.enumerate() {
                            if index == ssh_start {
                                menu = menu.separator().label("SSH");
                            }
                            let model = menu_model.clone();
                            menu = menu.item(PopupMenuItem::new(name).on_click(
                                move |_, window, cx| {
                                    let profile = id.clone();
                                    model.update(cx, |model, cx| {
                                        model.new_tab(
                                            None,
                                            Some(profile),
                                            Some(pane_id),
                                            window,
                                            cx,
                                        );
                                    });
                                },
                            ));
                        }
                        if ssh_profiles.is_empty() {
                            menu = menu.separator().label("SSH");
                        }
                        menu =
                            menu.menu("Nuevo perfil SSH…", Box::new(crate::actions::NewSshProfile));
                        menu = menu.separator().label("Agentes");
                        for (kind, label, icon) in agents.clone() {
                            let model = menu_model.clone();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .icon(KitIcon::default().path(icon))
                                    .on_click(move |_, window, cx| {
                                        model.update(cx, |model, cx| {
                                            model.launch_agent(
                                                &kind,
                                                None,
                                                Some(pane_id),
                                                window,
                                                cx,
                                            );
                                        });
                                    }),
                            );
                        }
                        menu.separator()
                            .menu("Dividir a la derecha", Box::new(SplitRight))
                            .menu("Dividir hacia abajo", Box::new(SplitDown))
                            .menu("Cerrar panel", Box::new(ClosePane))
                    }),
            );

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

/// Menú contextual de una pestaña. Cada entrada actúa sobre la pestaña
/// pulsada, no sobre la enfocada.
fn tab_context_menu(
    menu: PopupMenu,
    model: &Entity<AppModel>,
    tab: TabId,
    custom_title: bool,
) -> PopupMenu {
    let rename = model.clone();
    let reset = model.clone();
    let close = model.clone();
    menu.item(
        PopupMenuItem::new("Renombrar…").on_click(move |_, window, cx| {
            rename.update(cx, |model, cx| model.activate_tab(tab, window, cx));
            window.dispatch_action(Box::new(RenameTab), cx);
        }),
    )
    .item(
        PopupMenuItem::new("Restaurar nombre")
            .disabled(!custom_title)
            .on_click(move |_, _, cx| {
                reset.update(cx, |model, cx| model.reset_tab_title(tab, cx));
            }),
    )
    .separator()
    .item(
        PopupMenuItem::new("Cerrar terminal").on_click(move |_, window, cx| {
            close.update(cx, |model, cx| {
                model.request_close(CloseTarget::Tab(tab), window, cx)
            });
        }),
    )
}
