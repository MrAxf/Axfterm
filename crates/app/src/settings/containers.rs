//! Sección Contenedores: activar la sección del panel derecho y mostrar los
//! detenidos. El CLI, el intervalo y las líneas de logs se editan en
//! `config.toml`.

use axf_ui::components::SwitchField;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

use super::SettingsView;
use super::controls::{hint, row, section_title};

impl SettingsView {
    pub(super) fn render_containers(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let containers = self.draft.config().containers.clone();
        let enabled_view = cx.entity().downgrade();
        let stopped_view = enabled_view.clone();
        let enabled = SwitchField::new("settings-containers-enabled")
            .checked(containers.enabled)
            .label("Mostrar contenedores")
            .on_click(move |checked, _, cx| {
                enabled_view
                    .update(cx, |this, cx| {
                        this.draft.set_containers_enabled(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let stopped = SwitchField::new("settings-containers-stopped")
            .checked(containers.show_stopped)
            .disabled(!containers.enabled)
            .label("Incluir los detenidos")
            .on_click(move |checked, _, cx| {
                stopped_view
                    .update(cx, |this, cx| {
                        this.draft.set_containers_show_stopped(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Contenedores",
                "Docker o Podman del proyecto, en local o dentro de su distro WSL. Sin red.",
                cx,
            ))
            .child(row(
                "Sección",
                Some("Solo se consulta el CLI mientras la sección está a la vista."),
                enabled,
                cx,
            ))
            .child(row("Detenidos", None, stopped, cx))
            .child(hint(
                format!(
                    "CLI «{}», relectura cada {:.1} s y {} líneas de logs. Se cambian en \
                     [containers] de config.toml.",
                    containers.cli,
                    containers.refresh_ms as f32 / 1000.0,
                    containers.logs_tail
                ),
                cx,
            ))
            .into_any_element()
    }
}
