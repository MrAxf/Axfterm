//! Zona de commit de la sección «Cambios»: botón que abre el asistente (con
//! la cabecera del borrador debajo) o campo libre, según la config, y
//! «Preparar todo» mientras no hay nada preparado.

use axf_git::Group;
use axf_ui::components::{Button, ControlSize, Icon, IconSize, TextField, text_tooltip};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::actions::STAGE_ALL;
use super::drafts::COMMIT;
use super::rows::Row;
use super::{GitView, parts};
use crate::actions::{GitCommit, GitStageAll};

impl GitView {
    pub(super) fn render_commit(
        &self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let project = self.project?;
        if self.status.as_ref()?.files.is_empty() {
            return None;
        }
        let draft = self.draft()?.clone();
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let staged = self.staged_count(cx);
        let busy = self.is_busy(project, COMMIT);
        let conventional = self.conventional(cx);
        let pending = conventional
            .then(|| draft.wizard.read(cx).pending_header(cx))
            .flatten();
        let label = match (conventional, pending.is_some()) {
            _ if busy => "Confirmando…",
            (true, true) => "Continuar commit…",
            (true, false) => "Commit…",
            (false, _) => "Commit",
        };
        let button = Button::new("git-commit", label)
            .icon(icons::GIT_COMMIT)
            .spinning(busy)
            .primary()
            .small()
            .full_width()
            .when(staged > 0 && !busy, |button| {
                button.badge(staged.to_string())
            })
            .disabled(busy || staged == 0)
            .tooltip(match staged {
                0 => "No hay cambios preparados".to_owned(),
                1 => "Confirmar 1 archivo preparado".to_owned(),
                count => format!("Confirmar {count} archivos preparados"),
            })
            .on_click(|_, window, cx| window.dispatch_action(Box::new(GitCommit), cx));
        let pending_changes = self.rows.iter().any(|row| {
            matches!(
                row,
                Row::Group {
                    group: Group::Changes,
                    ..
                }
            )
        });
        let stage_all = (staged == 0 && pending_changes).then(|| {
            let running = self.is_busy(project, STAGE_ALL);
            Button::new("git-stage-all", "Preparar todo")
                .icon(icons::PLUS)
                .spinning(running)
                .secondary()
                .small()
                .full_width()
                .disabled(running)
                .tooltip(if self.filter.is_some() {
                    "Preparar los cambios del agente"
                } else {
                    "Preparar todos los cambios"
                })
                .on_click(|_, window, cx| window.dispatch_action(Box::new(GitStageAll), cx))
        });
        let line = div().flex().gap(metrics.spacing_xs());
        let content = if conventional {
            line.child(div().flex_1().min_w_0().child(button))
                .children(stage_all.map(|button| div().flex_1().min_w_0().child(button)))
                .into_any_element()
        } else {
            let focused = draft.message.read(cx).focus_handle(cx).is_focused(window);
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xs())
                .child(
                    line.items_center()
                        .child(
                            parts::well(focused, cx)
                                .flex_1()
                                .h(metrics.control_height_sm())
                                .child(
                                    div().flex_1().min_w_0().child(
                                        TextField::new(draft.message.clone())
                                            .size(ControlSize::Sm)
                                            .borderless()
                                            .aria_label("Mensaje del commit")
                                            .full_width(),
                                    ),
                                ),
                        )
                        .child(div().flex_shrink_0().child(button)),
                )
                .children(stage_all)
                .into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(metrics.spacing_xs())
                .px(metrics.spacing_sm())
                .pb(metrics.spacing_sm())
                .child(content)
                .when_some(pending, |this, header| {
                    this.child(
                        div()
                            .id("git-draft")
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_sm())
                            .px(metrics.spacing_sm())
                            .py(metrics.spacing_xs())
                            .rounded(metrics.radius_md())
                            .bg(ui.background.opacity(0.55))
                            .cursor_pointer()
                            .hover(|this| this.bg(ui.ghost_hover))
                            .tooltip(text_tooltip("Seguir con el borrador"))
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(GitCommit), cx);
                            })
                            .child(Icon::new(icons::RENAME).size(IconSize::Xs).color(ui.subtle))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(mono)
                                    .text_size(metrics.palette_meta_size())
                                    .text_color(ui.muted)
                                    .child(header),
                            ),
                    )
                })
                .into_any_element(),
        )
    }
}
