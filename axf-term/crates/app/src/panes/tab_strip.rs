//! Tira de pestañas de un panel: pestañas arrastrables, `+` con menú de
//! perfiles y acciones del panel.

use axf_ui::components::{IconButton, IconSize, TabView};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::{DropdownMenu as _, PopupMenuItem};
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use super::drag::{DragGhost, TabDrag};
use super::pane::PaneView;
use crate::actions::{ClosePane, SplitDown, SplitRight};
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
        let pane_focused = model.workspace.focused().pane == pane_id;
        let entries: Vec<_> = pane
            .tabs
            .iter()
            .filter_map(|tab| {
                let data = model.workspace.tab(*tab)?;
                Some(tab_info::entry(model, *tab, data, cx))
            })
            .collect();
        let active = pane.active;
        let profiles: Vec<(axf_config::ProfileId, String)> = model
            .config
            .profiles
            .iter()
            .map(|profile| (profile.id.clone(), profile.name.clone()))
            .collect();

        let mut tabs = Vec::with_capacity(entries.len());
        for (index, entry) in entries.into_iter().enumerate() {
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
            let drop = self.model.clone();
            let middle = self.model.clone();
            tabs.push(
                div()
                    .id(("tab", tab.get()))
                    .flex_shrink_0()
                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| DragGhost::tab(drag)))
                    .rounded(metrics.radius_md())
                    .drag_over::<TabDrag>(move |style, _, _, _| {
                        style.border_l_2().border_color(ui.accent)
                    })
                    .on_drop(move |drag: &TabDrag, window, cx| {
                        let moved = drag.tab;
                        drop.update(cx, |model, cx| {
                            model.drop_tab_on_strip(moved, pane_id, index, window, cx);
                        });
                    })
                    .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                        middle.update(cx, |model, cx| model.close_tab(tab, window, cx));
                    })
                    .child(
                        TabView::new(format!("tab-view-{}", tab.get()), title)
                            .icon(icon)
                            .active(is_active)
                            .focused(is_active && pane_focused)
                            .status(status)
                            .on_click(move |_, window, cx| {
                                activate
                                    .update(cx, |model, cx| model.activate_tab(tab, window, cx));
                            })
                            .on_close(move |_, window, cx| {
                                close.update(cx, |model, cx| model.close_tab(tab, window, cx));
                            }),
                    )
                    .into_any_element(),
            );
        }

        let append = self.model.clone();
        let strip = div()
            .id(("tab-strip", pane_id.get()))
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .children(tabs)
            // Hueco tras la última pestaña: soltar aquí la añade al final.
            .child(
                div()
                    .id(("tab-strip-tail", pane_id.get()))
                    .flex_1()
                    .min_w(metrics.spacing_xl())
                    .h_full()
                    .rounded(metrics.radius_md())
                    .drag_over::<TabDrag>(move |style, _, _, _| style.bg(ui.accent_soft))
                    .on_drop(move |drag: &TabDrag, window, cx| {
                        let moved = drag.tab;
                        append.update(cx, |model, cx| {
                            model.drop_tab_on_strip(moved, pane_id, usize::MAX, window, cx);
                        });
                    }),
            );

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
                    .tooltip("Nueva terminal")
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
                    .tooltip("Perfiles y panel")
                    .dropdown_menu(move |mut menu, _, _| {
                        for (id, name) in profiles.clone() {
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
            .border_color(ui.text.opacity(0.06))
            .child(strip)
            .child(actions)
            .into_any_element()
    }
}
