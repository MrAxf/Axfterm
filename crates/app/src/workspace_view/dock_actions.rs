//! Acciones del panel derecho: mostrar/plegar, enfocar el explorador,
//! refrescarlo y revelar en él la carpeta de la terminal enfocada.

use axf_ui::gpui::{Context, InteractiveElement};

use super::WorkspaceView;
use crate::actions;

impl WorkspaceView {
    /// Añade a `element` los handlers de las acciones del panel derecho.
    pub(super) fn with_dock_actions<E: InteractiveElement>(
        element: E,
        cx: &mut Context<'_, Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &actions::ToggleDock, _, cx| {
                // Al plegarse, el dock emite `Dismiss` y la terminal recupera
                // el foco.
                this.right_dock.update(cx, |dock, cx| dock.toggle(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::FocusExplorer, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.focus_explorer(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::RefreshExplorer, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.refresh_explorer(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::RevealInExplorer, _, cx| {
                let target = this.model.read(cx).focused_terminal_dir(cx);
                match target {
                    Some((project, rel)) => this
                        .right_dock
                        .update(cx, |dock, cx| dock.reveal(project, &rel, cx)),
                    None => this.model.update(cx, |model, cx| {
                        model.notify_info(
                            "La terminal no está dentro de su proyecto",
                            None,
                            None,
                            cx,
                        );
                    }),
                }
            }))
    }
}
