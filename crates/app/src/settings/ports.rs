//! Sección Puertos: activar la sección del panel derecho y mostrar los
//! procesos del sistema. El intervalo se edita en `config.toml`.

use axf_ui::components::SwitchField;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

use super::SettingsView;
use super::controls::{hint, row, section_title};

impl SettingsView {
    pub(super) fn render_ports(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let ports = self.draft.config().ports.clone();
        let enabled_view = cx.entity().downgrade();
        let system_view = enabled_view.clone();
        let enabled = SwitchField::new("settings-ports-enabled")
            .checked(ports.enabled)
            .label("Mostrar puertos")
            .on_click(move |checked, _, cx| {
                enabled_view
                    .update(cx, |this, cx| {
                        this.draft.set_ports_enabled(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let system = SwitchField::new("settings-ports-system")
            .checked(ports.show_system)
            .disabled(!ports.enabled)
            .label("Incluir procesos del sistema en «todos»")
            .on_click(move |checked, _, cx| {
                system_view
                    .update(cx, |this, cx| {
                        this.draft.set_ports_show_system(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Puertos",
                "Puertos TCP en escucha de los procesos del proyecto o de todo el equipo. \
                 Se leen de la tabla de sockets del sistema, sin red.",
                cx,
            ))
            .child(row(
                "Sección",
                Some("Solo se lee la tabla mientras la sección está a la vista."),
                enabled,
                cx,
            ))
            .child(row("Sistema", None, system, cx))
            .child(hint(
                format!(
                    "Relectura cada {:.1} s. Se cambia en [ports] de config.toml.",
                    ports.refresh_ms as f32 / 1000.0
                ),
                cx,
            ))
            .into_any_element()
    }
}
