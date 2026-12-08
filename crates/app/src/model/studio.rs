//! Ganchos de Studio sobre el modelo (solo con la feature `studio`).

use axf_ui::gpui::{Context, Window};

use super::{AppModel, ModelEvent};
use crate::appearance;
use crate::studio::Seed;

impl AppModel {
    /// Siembra la demo: agentes sintéticos y shells a rellenar.
    pub(crate) fn studio_seed(&mut self, seed: Seed, cx: &mut Context<'_, Self>) {
        self.agents.seed(&seed.agents);
        self.studio_shells = seed.shells;
        cx.notify();
    }

    /// Escribe un comando inocuo en las shells de la demo y arranca las
    /// terminales activas de cada panel.
    pub(crate) fn studio_type_in_shells(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        for tab in self.studio_shells.clone() {
            self.ensure_terminal(tab, false, window, cx);
            let Some(terminal) = self.workspace.tab(tab).map(|tab| tab.terminal_id) else {
                continue;
            };
            if let Some(view) = self.terminal_view(terminal) {
                view.read(cx).send_command("dir");
            }
        }
    }

    /// Aplica tema y tamaño base de la UI sin tocar `config.toml`.
    pub(crate) fn studio_appearance(
        &mut self,
        theme: &str,
        font_size: f32,
        cx: &mut Context<'_, Self>,
    ) {
        self.config.ui.theme = theme.to_owned();
        self.config.ui.font_size = font_size;
        let _ = appearance::apply(cx, &self.config, &self.themes);
        cx.emit(ModelEvent::AppearanceChanged);
        cx.notify();
    }

    /// Cierra todas las pestañas (escena de bienvenida).
    pub(crate) fn studio_close_all(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let tabs: Vec<_> = self.workspace.tabs().map(|(tab, _)| tab).collect();
        for tab in tabs {
            self.close_tab(tab, window, cx);
        }
        self.notices.clear();
        cx.notify();
    }

    /// Quita los avisos para que no tapen la captura.
    pub(crate) fn studio_clear_notices(&mut self, cx: &mut Context<'_, Self>) {
        self.notices.clear();
        self.notice_log.clear();
        cx.notify();
    }

    /// Siembra el historial de notificaciones con avisos de ejemplo.
    pub(crate) fn studio_seed_notices(&mut self, cx: &mut Context<'_, Self>) {
        let tab = self.workspace.tabs().next().map(|(tab, _)| tab);
        self.notify_warning("config.toml: color de tema inválido en [ui].accent", cx);
        self.notify_info(
            "Claude Code necesita permiso",
            Some("Quiere ejecutar «cargo test -p axf_core»".to_owned()),
            tab,
            cx,
        );
        self.notify_info(
            "Codex terminó",
            Some("3 archivos modificados".to_owned()),
            tab,
            cx,
        );
    }
}
