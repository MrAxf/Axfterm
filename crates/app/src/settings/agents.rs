//! Sección Agentes: detección, avisos e intervalo de escaneo.

use axf_ui::components::SwitchField;
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

use super::SettingsView;
use super::controls::{hint, row, section_title, slider};

impl SettingsView {
    pub(super) fn render_agents(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let agents = self.draft.config().agents.clone();
        let enabled_view = cx.entity().downgrade();
        let notify_view = enabled_view.clone();
        let quota_view = enabled_view.clone();
        let fullscreen_view = enabled_view.clone();
        let enabled = SwitchField::new("settings-agents-enabled")
            .checked(agents.enabled)
            .label("Detectar agentes")
            .on_click(move |checked, _, cx| {
                enabled_view
                    .update(cx, |this, cx| {
                        this.draft.set_agents_enabled(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let notify = SwitchField::new("settings-agents-notify")
            .checked(agents.notify_on_attention)
            .disabled(!agents.enabled)
            .label("Avisar cuando un agente necesita atención")
            .on_click(move |checked, _, cx| {
                notify_view
                    .update(cx, |this, cx| {
                        this.draft.set_notify_on_attention(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let quota = SwitchField::new("settings-agents-quota")
            .checked(agents.show_quota)
            .label("Mostrar la cuota de la suscripción")
            .on_click(move |checked, _, cx| {
                quota_view
                    .update(cx, |this, cx| {
                        this.draft.set_show_quota(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let fullscreen = SwitchField::new("settings-agents-fullscreen")
            .checked(agents.fullscreen_tui)
            .label("Agentes a pantalla completa")
            .on_click(move |checked, _, cx| {
                fullscreen_view
                    .update(cx, |this, cx| {
                        this.draft.set_fullscreen_tui(*checked);
                        cx.notify();
                    })
                    .ok();
            });
        let custom = match agents.custom.len() {
            0 => "No hay agentes personalizados.".to_owned(),
            1 => "Hay 1 agente personalizado.".to_owned(),
            count => format!("Hay {count} agentes personalizados."),
        };
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Agentes",
                "opencode, Copilot, Claude Code, agy, Gemini y Codex se detectan en local, sin red.",
                cx,
            ))
            .child(row("Detección", None, enabled, cx))
            .child(row("Avisos", None, notify, cx))
            .child(row(
                "Cuota",
                Some("Anillo en los botones de agente; solo con datos locales del CLI (hoy, Codex)."),
                quota,
                cx,
            ))
            .child(row(
                "Pantalla completa",
                Some("Claude Code ocupa todo el alto con su propio scroll. Vale para las pestañas nuevas."),
                fullscreen,
                cx,
            ))
            .child(row(
                "Intervalo de escaneo",
                Some("Cada cuánto se revisa el árbol de procesos."),
                slider(
                    &self.sliders.scan,
                    "Intervalo de escaneo",
                    format!("{:.1} s", agents.scan_interval_ms as f32 / 1000.0),
                    cx,
                ),
                cx,
            ))
            .child(hint(
                format!("{custom} Se definen con [[agents.custom]] en config.toml."),
                cx,
            ))
            .into_any_element()
    }
}
