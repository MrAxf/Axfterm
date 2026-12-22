//! Tarjeta de la rama actual: abre el selector de ramas (que flota bajo
//! ella) y sincroniza o publica con el botón de la derecha.

use axf_git::Branch;
use axf_ui::components::{Icon, IconSize, text_tooltip};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, deferred, div, relative,
};
use axf_ui::{icons, theme};

use super::GitView;

impl GitView {
    pub(super) fn render_branch_card(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let branch = &self.status.as_ref()?.branch;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let syncing = self
            .project
            .is_some_and(|project| self.model.read(cx).git_syncing(project));
        let open = self.branches.is_some();
        let detail = match &branch.upstream {
            _ if syncing => "Sincronizando…".to_owned(),
            Some(upstream) => format!("→ {upstream}"),
            None => "sin upstream".to_owned(),
        };
        let line = || {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        let main = div()
            .id("git-branch")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .hover(|this| this.bg(ui.ghost_hover))
            .tooltip(text_tooltip("Cambiar de rama"))
            .on_click(cx.listener(|this, _, window, cx| this.open_branches(false, window, cx)))
            .child(
                Icon::new(icons::GIT_BRANCH)
                    .size(IconSize::Md)
                    .color(ui.accent),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        line()
                            .text_size(metrics.palette_label_size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.text)
                            .child(branch.display()),
                    )
                    .child(
                        line()
                            .text_size(metrics.palette_meta_size())
                            .font_family(mono)
                            .text_color(ui.subtle)
                            .child(detail),
                    ),
            )
            .child(
                Icon::new(icons::CHEVRON_DOWN)
                    .size(IconSize::Xs)
                    .color(ui.subtle),
            );
        let bounds = self.branch_bounds.clone();
        let card = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .p(metrics.spacing_xs())
            .rounded(metrics.radius_lg())
            .bg(ui.ghost_hover)
            .border_1()
            .border_color(if open { ui.accent_muted } else { ui.divider })
            .when(open, |this| this.shadow(vec![metrics.focus_glow(ui.glow)]))
            .on_prepaint(move |value, _, _| bounds.set(value))
            .child(main)
            .children(self.render_sync(branch, syncing, cx));
        Some(
            div()
                .relative()
                .flex_shrink_0()
                .px(metrics.spacing_sm())
                .pb(metrics.spacing_sm())
                .child(card)
                .when_some(self.branches.clone(), |this, picker| {
                    this.child(
                        deferred(
                            div()
                                .absolute()
                                .top(relative(1.0))
                                .left(metrics.spacing_sm())
                                .right(metrics.spacing_sm())
                                .occlude()
                                .on_mouse_down_out(cx.listener(
                                    |this, event: &MouseDownEvent, window, cx| {
                                        // El clic en la tarjeta ya lo cierra.
                                        if !this.branch_bounds.get().contains(&event.position) {
                                            this.close_branches(window, cx);
                                        }
                                    },
                                ))
                                .child(picker),
                        )
                        .with_priority(1),
                    )
                })
                .into_any_element(),
        )
    }

    /// Botón de sincronizar (`↓N ↑N`) o, sin upstream, «Publicar». Con HEAD
    /// suelto o sin commits no hay nada que sincronizar.
    fn render_sync(
        &self,
        branch: &Branch,
        syncing: bool,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        if branch.head.is_none() || branch.oid.is_none() {
            return None;
        }
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let publish = branch.upstream.is_none() && !syncing;
        let (icon, tooltip) = if syncing {
            (icons::LOADER, "Sincronizando…".to_owned())
        } else if publish {
            (
                icons::ARROW_BAR_UP,
                "Publicar la rama (push -u) en segundo plano".to_owned(),
            )
        } else {
            (
                icons::GIT_SYNC,
                format!(
                    "Sincronizar: fetch, pull ↓{} y push ↑{}",
                    branch.behind, branch.ahead
                ),
            )
        };
        let counter = |arrow: &str, count: u32, color| {
            (count > 0 && !syncing)
                .then(|| div().text_color(color).child(format!("{arrow}{count}")))
        };
        Some(
            div()
                .id("git-sync")
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_xs())
                .h(metrics.control_height_sm())
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(if publish { ui.accent_muted } else { ui.divider })
                .when(publish, |this| this.bg(ui.accent_soft))
                .text_size(metrics.palette_meta_size())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.text)
                .tooltip(text_tooltip(tooltip))
                .when(!syncing, |this| {
                    this.cursor_pointer()
                        .hover(|this| this.bg(ui.ghost_active))
                        .on_click(cx.listener(|this, _, _, cx| this.sync_remote(cx)))
                })
                .child(
                    Icon::new(icon)
                        .size(IconSize::Sm)
                        .color(if publish { ui.accent } else { ui.muted })
                        .spin(syncing),
                )
                .children(counter("↓", branch.behind, ui.warning))
                .children(counter("↑", branch.ahead, ui.accent))
                .when(publish, |this| this.child("Publicar"))
                .into_any_element(),
        )
    }
}
