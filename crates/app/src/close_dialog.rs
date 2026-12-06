//! Diálogo «¿Cerrar…?»: confirma el cierre de una pestaña, un panel o un
//! proyecto con terminales vivas o agentes en marcha. Enter cierra, Esc
//! cancela.

use axf_ui::components::{Button, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use axf_ui::theme;

use crate::actions::{CONFIRM_CLOSE_CONTEXT, palette as nav};
use crate::model::{CloseSummary, CloseTarget};

/// Máximo de terminales listadas; el resto se resume en una línea.
const MAX_LISTED: usize = 6;

/// Resultado del diálogo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseDialogEvent {
    /// No cerrar.
    Cancel,
    /// Cerrar `target`.
    Confirm(CloseTarget),
}

/// Vista del diálogo.
#[derive(Debug)]
pub(crate) struct CloseDialog {
    target: CloseTarget,
    summary: CloseSummary,
    focus: FocusHandle,
}

impl EventEmitter<CloseDialogEvent> for CloseDialog {}

impl Focusable for CloseDialog {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CloseDialog {
    pub(crate) fn new(
        target: CloseTarget,
        summary: CloseSummary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            target,
            summary,
            focus,
        }
    }

    fn confirm(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(CloseDialogEvent::Confirm(self.target));
    }
}

impl Render for CloseDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        let hidden = self.summary.items.len().saturating_sub(MAX_LISTED);
        let items = self.summary.items.iter().take(MAX_LISTED).map(|item| {
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .min_w_0()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(ui.text)
                        .child(item.title.clone()),
                )
                .when_some(item.agent.clone(), |this, agent| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(agent),
                    )
                })
        });
        div()
            .key_context(CONFIRM_CLOSE_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(CloseDialogEvent::Cancel)))
            .on_action(cx.listener(|this, _: &nav::Accept, _, cx| this.confirm(cx)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width_sm())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_xs())
                    .text_color(ui.text)
                    .text_size(metrics.palette_label_size())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.summary.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pb(metrics.spacing_md())
                    .child(
                        div()
                            .text_color(ui.muted)
                            .child(self.summary.message.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(metrics.spacing_xxs())
                            .children(items)
                            .when(hidden > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(metrics.palette_detail_size())
                                        .text_color(ui.muted)
                                        .child(format!("y {hidden} más")),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .py(metrics.spacing_sm())
                    .border_t_1()
                    .border_color(divider)
                    .bg(ui.background.opacity(0.35))
                    .child(div().flex_1())
                    .child(
                        Button::new("close-cancel", "Cancelar")
                            .ghost()
                            .shortcut("escape")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CloseDialogEvent::Cancel))),
                    )
                    .child(
                        Button::new("close-confirm", self.summary.confirm)
                            .danger()
                            .shortcut("enter")
                            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
                    ),
            )
    }
}
