//! Renombrar la pestaña enfocada: abre el diálogo y aplica su resultado.

use axf_ui::gpui::{AppContext as _, Context, InteractiveElement, Window};

use super::{Overlay, WorkspaceView};
use crate::actions;
use crate::rename_dialog::{RenameDialog, RenameDialogEvent};

impl WorkspaceView {
    /// Añade a `element` los handlers de renombrar y restaurar nombre.
    pub(super) fn with_rename_actions<E: InteractiveElement>(
        element: E,
        cx: &mut Context<'_, Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &actions::RenameTab, window, cx| {
                this.open_rename_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ResetTabTitle, _, cx| {
                if let Some(tab) = this.model.read(cx).workspace.focused().tab {
                    this.model
                        .update(cx, |model, cx| model.reset_tab_title(tab, cx));
                }
            }))
    }

    /// Abre el diálogo para la pestaña enfocada; sin pestaña no hace nada.
    fn open_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let Some(tab_id) = model.workspace.focused().tab else {
            return;
        };
        let Some(tab) = model.workspace.tab(tab_id).cloned() else {
            return;
        };
        let dialog = cx.new(|cx| RenameDialog::new(tab_id, &tab, window, cx));
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| {
                match event.clone() {
                    RenameDialogEvent::Cancel => this.close_overlay(window, cx),
                    RenameDialogEvent::Submit { tab, title } => {
                        this.model
                            .update(cx, |model, cx| model.rename_tab(tab, &title, cx));
                        this.close_overlay(window, cx);
                    }
                }
            });
        self.overlay = Some(Overlay::Rename {
            view: dialog,
            _subscription: subscription,
        });
        cx.notify();
    }
}
