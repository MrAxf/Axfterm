//! Cierre con confirmación: antes de cerrar una pestaña, un panel o un
//! proyecto con procesos en ejecución (o agentes en marcha) se pide
//! confirmación. Una shell ociosa en el prompt se cierra sin preguntar.
//!
//! Las vistas llaman a [`AppModel::request_close`]; si no hay nada vivo se
//! cierra en el acto, y si lo hay se emite [`ModelEvent::ConfirmClose`] para
//! que la ventana abra el diálogo. El diálogo confirma con
//! [`AppModel::close_target`].

use axf_ui::gpui::{App, Context, Window};
use axf_workspace::{PaneId, ProjectId, TabId};

use super::{AppModel, ModelEvent};

/// Qué se quiere cerrar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseTarget {
    /// Una pestaña y su terminal.
    Tab(TabId),
    /// Un panel con todas sus pestañas.
    Pane(PaneId),
    /// Un proyecto con todas sus terminales.
    Project(ProjectId),
    /// Las demás pestañas del panel de esta (ella se queda).
    OtherTabs(TabId),
    /// Todas las pestañas de un panel.
    PaneTabs(PaneId),
}

/// Una terminal viva que se perdería al cerrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActiveTerminal {
    /// Título visible de la pestaña.
    pub(crate) title: String,
    /// Agente detectado y su estado (`"Claude Code · Trabajando"`).
    pub(crate) agent: Option<String>,
}

/// Texto del diálogo de confirmación.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CloseSummary {
    /// Título del diálogo.
    pub(crate) title: String,
    /// Explicación de lo que se pierde.
    pub(crate) message: String,
    /// Terminales vivas afectadas.
    pub(crate) items: Vec<ActiveTerminal>,
    /// Etiqueta del botón que confirma.
    pub(crate) confirm: &'static str,
}

impl AppModel {
    /// Pide cerrar `target`: cierra en el acto si no hay terminales vivas y,
    /// si las hay, pide confirmación a la ventana.
    pub(crate) fn request_close(
        &mut self,
        target: CloseTarget,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.active_terminals(target, cx).is_empty() {
            self.close_target(target, window, cx);
        } else {
            cx.emit(ModelEvent::ConfirmClose(target));
        }
    }

    /// Cierra `target` sin preguntar.
    pub(crate) fn close_target(
        &mut self,
        target: CloseTarget,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match target {
            CloseTarget::Tab(tab) => self.close_tab(tab, window, cx),
            CloseTarget::Pane(pane) => self.close_pane(pane, window, cx),
            CloseTarget::Project(project) => self.remove_project(project, window, cx),
            CloseTarget::OtherTabs(keep) => {
                for tab in self.tabs_to_close(target) {
                    self.close_tab_in_place(tab, window, cx);
                }
                self.activate_tab(keep, window, cx);
            }
            CloseTarget::PaneTabs(_) => {
                for tab in self.tabs_to_close(target) {
                    self.close_tab_in_place(tab, window, cx);
                }
            }
        }
    }

    /// Pestañas que cerraría `target`.
    fn tabs_to_close(&self, target: CloseTarget) -> Vec<TabId> {
        let pane_tabs = |pane: PaneId| {
            self.workspace
                .pane(pane)
                .map(|pane| pane.tabs.clone())
                .unwrap_or_default()
        };
        match target {
            CloseTarget::Tab(tab) => vec![tab],
            CloseTarget::Pane(pane) | CloseTarget::PaneTabs(pane) => pane_tabs(pane),
            CloseTarget::Project(project) => self.workspace.tabs_of_project(project),
            CloseTarget::OtherTabs(keep) => self
                .workspace
                .pane_of_tab(keep)
                .map(pane_tabs)
                .unwrap_or_default()
                .into_iter()
                .filter(|tab| *tab != keep)
                .collect(),
        }
    }

    /// Texto del diálogo para `target`; `None` si ya no hay nada vivo que
    /// cerrar (p. ej. el proceso terminó mientras se decidía).
    pub(crate) fn close_summary(&self, target: CloseTarget, cx: &App) -> Option<CloseSummary> {
        let items = self.active_terminals(target, cx);
        if items.is_empty() {
            return None;
        }
        let project = match target {
            CloseTarget::Project(project) => self
                .workspace
                .project(project)
                .map(|project| project.name.clone()),
            _ => None,
        };
        Some(summary(target, project.as_deref(), items))
    }

    /// Pestañas de `target` cuya shell ejecuta algún programa (según el último
    /// escaneo de procesos) o tiene un agente en marcha.
    pub(super) fn active_terminals(&self, target: CloseTarget, cx: &App) -> Vec<ActiveTerminal> {
        self.tabs_to_close(target)
            .into_iter()
            .filter_map(|tab_id| {
                let tab = self.workspace.tab(tab_id)?;
                let view = self.terminal_view(tab.terminal_id)?;
                if !view.read(cx).is_running() {
                    return None;
                }
                let agent = self
                    .agents
                    .badge(tab_id)
                    .filter(|badge| badge.state != axf_agents::AgentState::Stopped)
                    .map(|badge| format!("{} · {}", badge.label, badge.state.label()));
                // Una shell esperando en el prompt se cierra sin preguntar.
                if agent.is_none() && !self.busy_tabs.contains(&tab_id) {
                    return None;
                }
                Some(ActiveTerminal {
                    title: tab.title.clone(),
                    agent,
                })
            })
            .collect()
    }
}

/// Compone el texto del diálogo (puro, para poder probarlo).
fn summary(target: CloseTarget, project: Option<&str>, items: Vec<ActiveTerminal>) -> CloseSummary {
    let agents = items.iter().filter(|item| item.agent.is_some()).count();
    let count = items.len();
    let what = match (count, agents) {
        (1, 1) => "Hay un agente en marcha".to_owned(),
        (1, _) => "Hay un proceso en ejecución".to_owned(),
        (n, 0) => format!("Hay {n} terminales con procesos en ejecución"),
        (n, 1) => format!("Hay {n} terminales con procesos en ejecución, una con un agente"),
        (n, a) => format!("Hay {n} terminales con procesos en ejecución, {a} con agentes"),
    };
    let (title, confirm) = match target {
        CloseTarget::Tab(_) if agents > 0 => ("¿Cerrar el agente?".to_owned(), "Cerrar"),
        CloseTarget::Tab(_) => ("¿Cerrar la terminal?".to_owned(), "Cerrar"),
        CloseTarget::Pane(_) => ("¿Cerrar el panel?".to_owned(), "Cerrar panel"),
        CloseTarget::OtherTabs(_) => ("¿Cerrar las demás terminales?".to_owned(), "Cerrar"),
        CloseTarget::PaneTabs(_) => (
            "¿Cerrar todas las terminales del panel?".to_owned(),
            "Cerrar todas",
        ),
        CloseTarget::Project(_) => (
            match project {
                Some(name) => format!("¿Quitar el proyecto «{name}»?"),
                None => "¿Quitar el proyecto?".to_owned(),
            },
            "Quitar proyecto",
        ),
    };
    let message = format!("{what}. Al cerrar se terminarán sus procesos.");
    CloseSummary {
        title,
        message,
        items,
        confirm,
    }
}

#[cfg(test)]
mod tests {
    use axf_workspace::{PaneId, ProjectId, TabId};

    use super::{ActiveTerminal, CloseTarget, summary};

    fn shell(title: &str) -> ActiveTerminal {
        ActiveTerminal {
            title: title.to_owned(),
            agent: None,
        }
    }

    fn agent(title: &str) -> ActiveTerminal {
        ActiveTerminal {
            title: title.to_owned(),
            agent: Some("Claude Code · Trabajando".to_owned()),
        }
    }

    #[test]
    fn una_pestana_con_agente_habla_del_agente() {
        let text = summary(CloseTarget::Tab(TabId::new(1)), None, vec![agent("api")]);
        assert_eq!(text.title, "¿Cerrar el agente?");
        assert!(text.message.starts_with("Hay un agente en marcha"));
    }

    #[test]
    fn una_shell_viva_habla_de_la_terminal() {
        let text = summary(CloseTarget::Tab(TabId::new(1)), None, vec![shell("pwsh")]);
        assert_eq!(text.title, "¿Cerrar la terminal?");
        assert!(text.message.starts_with("Hay un proceso en ejecución"));
    }

    #[test]
    fn proyecto_cuenta_terminales_y_agentes() {
        let text = summary(
            CloseTarget::Project(ProjectId::new(1)),
            Some("web"),
            vec![shell("a"), agent("b"), agent("c")],
        );
        assert_eq!(text.title, "¿Quitar el proyecto «web»?");
        assert_eq!(text.confirm, "Quitar proyecto");
        assert!(
            text.message
                .starts_with("Hay 3 terminales con procesos en ejecución, 2 con agentes")
        );
    }

    #[test]
    fn panel_con_varias_shells() {
        let text = summary(
            CloseTarget::Pane(PaneId::new(1)),
            None,
            vec![shell("a"), shell("b")],
        );
        assert_eq!(text.title, "¿Cerrar el panel?");
        assert!(
            text.message
                .starts_with("Hay 2 terminales con procesos en ejecución.")
        );
    }

    #[test]
    fn cerrar_las_demas_y_todas_tienen_su_titulo() {
        let others = summary(
            CloseTarget::OtherTabs(TabId::new(1)),
            None,
            vec![shell("a")],
        );
        assert_eq!(others.title, "¿Cerrar las demás terminales?");
        let all = summary(
            CloseTarget::PaneTabs(PaneId::new(1)),
            None,
            vec![shell("a"), agent("b")],
        );
        assert_eq!(all.title, "¿Cerrar todas las terminales del panel?");
        assert_eq!(all.confirm, "Cerrar todas");
    }
}
