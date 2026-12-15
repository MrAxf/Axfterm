//! Acciones del panel derecho: mostrar/plegar, enfocar el explorador, los
//! contenedores, los puertos o Git, refrescarlos, Compose up/down y revelar en el
//! explorador la carpeta de la terminal enfocada.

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
            .on_action(cx.listener(|this, _: &actions::MoveDockPanelUp, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.move_active_panel(false, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::MoveDockPanelDown, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.move_active_panel(true, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::FocusExplorer, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.focus_explorer(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::RefreshExplorer, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.refresh_explorer(cx));
            }))
            .on_action(
                cx.listener(|this, _: &actions::FocusContainers, window, cx| {
                    this.right_dock
                        .update(cx, |dock, cx| dock.focus_containers(window, cx));
                }),
            )
            .on_action(cx.listener(|this, _: &actions::RefreshContainers, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.refresh_containers(cx));
            }))
            .on_action(
                cx.listener(|this, _: &actions::ToggleAllContainers, _, cx| {
                    this.right_dock
                        .update(cx, |dock, cx| dock.toggle_all_containers(cx));
                }),
            )
            .on_action(cx.listener(|this, _: &actions::FocusPorts, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.focus_ports(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::RefreshPorts, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.refresh_ports(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::ToggleAllPorts, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.toggle_all_ports(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::FocusGit, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.focus_git(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::RefreshGit, _, cx| {
                this.right_dock.update(cx, |dock, cx| dock.refresh_git(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::GitStageAll, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.git_stage_all(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::GitCommit, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.git_commit(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::GitOpenDiff, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.git_open_diff(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::GitPush, window, cx| {
                this.right_dock.update(cx, |dock, cx| {
                    dock.git_remote(axf_git::Remote::Push, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::GitPull, window, cx| {
                this.right_dock.update(cx, |dock, cx| {
                    dock.git_remote(axf_git::Remote::Pull, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::GitFetch, window, cx| {
                this.right_dock.update(cx, |dock, cx| {
                    dock.git_remote(axf_git::Remote::Fetch, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::GitToggleTreeView, _, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.git_toggle_tree(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::GitFocusGraph, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.focus_git_graph(window, cx));
            }))
            .on_action(
                cx.listener(|this, _: &actions::GitToggleGraphScope, _, cx| {
                    this.right_dock
                        .update(cx, |dock, cx| dock.git_toggle_graph_scope(cx));
                }),
            )
            .on_action(cx.listener(|this, _: &actions::GitSync, _, cx| {
                this.right_dock.update(cx, |dock, cx| dock.git_sync(cx));
            }))
            .on_action(
                cx.listener(|this, _: &actions::GitSwitchBranch, window, cx| {
                    this.right_dock
                        .update(cx, |dock, cx| dock.git_branches(false, window, cx));
                }),
            )
            .on_action(
                cx.listener(|this, _: &actions::GitCreateBranch, window, cx| {
                    this.right_dock
                        .update(cx, |dock, cx| dock.git_branches(true, window, cx));
                }),
            )
            .on_action(cx.listener(|this, _: &actions::ComposeUp, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.compose_up(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::ComposeDown, window, cx| {
                this.right_dock
                    .update(cx, |dock, cx| dock.compose_down(window, cx));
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
