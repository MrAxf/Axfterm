//! Confirmación de cierre: abre el diálogo cuando el modelo lo pide y aplica
//! su resultado.

use axf_ui::gpui::{AppContext as _, Context, Window};

use super::{Overlay, WorkspaceView};
use crate::close_dialog::{CloseDialog, CloseDialogEvent};
use crate::model::CloseTarget;

impl WorkspaceView {
    /// Abre el diálogo para `target`; si ya no queda nada vivo, cierra sin
    /// preguntar.
    pub(super) fn confirm_close(
        &mut self,
        target: CloseTarget,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(summary) = self.model.read(cx).close_summary(target, cx) else {
            self.model
                .update(cx, |model, cx| model.close_target(target, window, cx));
            return;
        };
        let dialog = cx.new(|cx| CloseDialog::new(target, summary, window, cx));
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| match *event {
                CloseDialogEvent::Cancel => this.close_overlay(window, cx),
                CloseDialogEvent::Confirm(target) => {
                    this.overlay = None;
                    this.model
                        .update(cx, |model, cx| model.close_target(target, window, cx));
                    cx.notify();
                }
            });
        self.overlay = Some(Overlay::Close {
            view: dialog,
            _subscription: subscription,
        });
        cx.notify();
    }
}
