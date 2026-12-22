//! Ganchos de Studio sobre el modelo (solo con la feature `studio`).

use axf_ui::gpui::{Context, Window};

use axf_agents::AgentState;
use axf_ui::icons;

use super::{AppModel, ModelEvent, Notice, NoticeAgent, NoticeTone};
use crate::appearance;
use crate::studio::Seed;

impl AppModel {
    /// Siembra la demo: agentes sintéticos y shells a rellenar.
    pub(crate) fn studio_seed(&mut self, seed: Seed, cx: &mut Context<'_, Self>) {
        self.agents.seed(&seed.agents);
        self.studio_shells = seed.shells;
        if let Some((tab, project, root)) = seed.agent_changes {
            self.studio_agent_changes(tab, project, &root);
        }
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

    /// Fuente del terminal con o sin ligaduras y una línea de muestra en la
    /// terminal enfocada. No toca `config.toml`; las escenas que lo usan van
    /// al final de la tabla porque la fuente se queda para las siguientes.
    pub(crate) fn studio_ligatures(&mut self, ligatures: bool, cx: &mut Context<'_, Self>) {
        self.config.terminal.font_family = Some("Cascadia Code".to_owned());
        self.config.terminal.font_ligatures = ligatures;
        let _ = appearance::apply(cx, &self.config, &self.themes);
        cx.emit(ModelEvent::AppearanceChanged);
        let view = self
            .workspace
            .focused()
            .tab
            .and_then(|tab| self.workspace.tab(tab))
            .and_then(|tab| self.terminal_view(tab.terminal_id));
        if let Some(view) = view {
            // Entre comillas: en cmd `>` y `|` redirigirían.
            view.read(cx)
                .send_command("echo \"=> != === -> <= >= :: |> www <!-- 0xFF\"");
        }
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

    /// Divide el panel enfocado sin abrir nada en el nuevo.
    pub(crate) fn studio_empty_pane(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let source = self.workspace.focused().pane;
        let split = self.workspace.split_pane(
            source,
            axf_workspace::SplitAxis::Horizontal,
            axf_workspace::Branch::Second,
            None,
        );
        if let Ok(pane) = split {
            self.activate_pane(pane, window, cx);
        }
    }

    /// Quita todos los proyectos (escena de la primera vez).
    pub(crate) fn studio_remove_projects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let projects: Vec<_> = self
            .workspace
            .projects()
            .iter()
            .map(|project| project.id)
            .collect();
        for project in projects {
            self.remove_project(project, window, cx);
        }
    }

    /// Quita los avisos para que no tapen la captura.
    pub(crate) fn studio_clear_notices(&mut self, cx: &mut Context<'_, Self>) {
        self.notices.clear();
        self.notice_log.clear();
        cx.notify();
    }

    /// Siembra avisos de ejemplo a partir de los agentes de la demo. Con
    /// `history`, los primeros quedan leídos para que el popover muestre
    /// también sus grupos de leídos.
    pub(crate) fn studio_seed_notices(&mut self, history: bool, cx: &mut Context<'_, Self>) {
        let agent = |model: &Self, state: AgentState| {
            let tab = model
                .workspace
                .tabs()
                .map(|(tab, _)| tab)
                .find(|tab| model.agents.state(*tab) == Some(state))?;
            let badge = model.agents.badge(tab)?;
            Some((tab, badge, model.tab_origin(tab)))
        };
        self.notify_info("Configuración recargada", None, None, cx);
        let commit = Notice::new(NoticeTone::Success, "Commit creado")
            .detail(Some("feat(ui): rediseño de las notificaciones".to_owned()))
            .meta(Some("atlas · main".to_owned()))
            .icon(icons::GIT_COMMIT);
        self.push_notice(commit, cx);
        if history {
            self.notice_log.mark_read();
        }
        self.notify_config_error(
            "config.toml no es válido",
            Some(
                "[ui].accent: «#ffc6» no es un color. Se usa la última configuración válida."
                    .to_owned(),
            ),
            cx,
        );
        let alerts = [
            (AgentState::Error, NoticeTone::Error, "terminó con error"),
            (AgentState::Finished, NoticeTone::Success, "terminó"),
            (
                AgentState::NeedsAttention,
                NoticeTone::Attention,
                "pide permiso",
            ),
        ];
        for (state, tone, verb) in alerts {
            let Some((tab, badge, meta)) = agent(self, state) else {
                continue;
            };
            let notice = Notice::new(tone, format!("{} {verb}", badge.label))
                .detail(badge.message.clone())
                .meta(meta)
                .tab(Some(tab))
                .agent(NoticeAgent {
                    icon: badge.icon.clone(),
                    state,
                });
            self.push_notice(notice, cx);
        }
    }
}
