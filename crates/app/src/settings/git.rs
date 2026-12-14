//! Sección Git: activar la integración, las decoraciones del explorador,
//! la rama en la sidebar y el commit guiado (Conventional Commits). El
//! ejecutable, el paginador y el intervalo se editan en `config.toml`.

use axf_ui::components::SwitchField;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

use super::SettingsView;
use super::controls::{hint, row, section_title};

impl SettingsView {
    pub(super) fn render_git(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let git = self.draft.config().git.clone();
        let enabled_view = cx.entity().downgrade();
        let decorations_view = enabled_view.clone();
        let branch_view = enabled_view.clone();
        let conventional_view = enabled_view.clone();
        let enabled = SwitchField::new("settings-git-enabled")
            .checked(git.enabled)
            .label("Usar git")
            .on_click(move |checked, _, cx| {
                enabled_view
                    .update(cx, |this, cx| {
                        this.draft.set_git_enabled(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let decorations = SwitchField::new("settings-git-decorations")
            .checked(git.explorer_decorations)
            .disabled(!git.enabled)
            .label("Color y letra de estado en el explorador")
            .on_click(move |checked, _, cx| {
                decorations_view
                    .update(cx, |this, cx| {
                        this.draft.set_git_explorer_decorations(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let branch = SwitchField::new("settings-git-branch")
            .checked(git.sidebar_branch)
            .disabled(!git.enabled)
            .label("Rama junto a cada proyecto de la sidebar")
            .on_click(move |checked, _, cx| {
                branch_view
                    .update(cx, |this, cx| {
                        this.draft.set_git_sidebar_branch(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let conventional = SwitchField::new("settings-git-conventional")
            .checked(git.conventional_commits)
            .disabled(!git.enabled)
            .label("Commit guiado paso a paso (Conventional Commits)")
            .on_click(move |checked, _, cx| {
                conventional_view
                    .update(cx, |this, cx| {
                        this.draft.set_git_conventional_commits(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let pager = if git.pager.trim().is_empty() {
            "sin paginador".to_owned()
        } else {
            format!("paginador «{}»", git.pager.trim())
        };
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Git",
                "Cambios del proyecto en el panel derecho, decoraciones en el explorador y \
                 rama en la sidebar. git se ejecuta en local o dentro de la distro WSL; las \
                 consultas automáticas nunca usan la red.",
                cx,
            ))
            .child(row(
                "Integración",
                Some(
                    "«Sincronizar» trae y sube cambios en segundo plano; push, pull y fetch \
                     sueltos se abren en una pestaña para ver la salida.",
                ),
                enabled,
                cx,
            ))
            .child(row("Explorador", None, decorations, cx))
            .child(row("Sidebar", None, branch, cx))
            .child(row(
                "Commit",
                Some("Tipo, ámbito, descripción, cuerpo, cambio incompatible y footers."),
                conventional,
                cx,
            ))
            .child(hint(
                format!(
                    "Ejecutable «{}», {pager}, sondeo cada {:.1} s sin watcher (WSL). Se cambian \
                     en [git] de config.toml.",
                    git.binary,
                    git.refresh_ms as f32 / 1000.0
                ),
                cx,
            ))
            .into_any_element()
    }
}
