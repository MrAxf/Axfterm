//! Qué ofrece el lanzador y cómo se filtra.
//!
//! [`LaunchChoices::of`] resuelve una vez, al abrir, los perfiles locales
//! (los SSH no: se abren como proyectos), los agentes lanzables con su cuota
//! y, desde una tira de pestañas, las acciones del panel. [`filter`] es puro.

use axf_agents::{AgentKind, Quota};
use axf_config::ProfileId;
use axf_ui::gpui::App;
use axf_workspace::ProjectId;

use crate::actions;
use crate::model::AppModel;
use crate::titlebar::shortcut;

/// Acciones del grupo «Panel», en orden.
const PANEL_ACTIONS: [&str; 3] = ["pane.split_right", "pane.split_down", "pane.close"];

/// Grupo de una fila, en el orden en que se pintan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    /// Perfiles de terminal.
    Terminal,
    /// Agentes.
    Agent,
    /// Acciones del panel.
    Panel,
}

impl Group {
    /// Título del grupo.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
            Self::Agent => "Agente",
            Self::Panel => "Panel",
        }
    }
}

/// Qué hace una fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Terminal con este perfil.
    Shell(ProfileId),
    /// Este agente.
    Agent(AgentKind),
    /// La acción con este id del registro.
    Action(&'static str),
}

/// Una fila del lanzador.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub(crate) group: Group,
    pub(crate) choice: Choice,
    pub(crate) label: String,
    pub(crate) icon: &'static str,
    /// Atajo que hace lo mismo, si lo hay.
    pub(crate) keys: Option<String>,
    /// Cuota del agente, si el CLI la deja en disco.
    pub(crate) quota: Option<Quota>,
}

/// Lo que se puede abrir en un proyecto.
#[derive(Clone, Debug)]
pub(crate) struct LaunchChoices {
    /// Nombre del perfil que abre «Nueva terminal».
    pub(crate) default_profile: Option<String>,
    pub(crate) items: Vec<Item>,
}

impl LaunchChoices {
    /// Opciones para `project`; con `panel`, también las acciones del panel.
    pub(crate) fn of(model: &AppModel, project: ProjectId, panel: bool, cx: &App) -> Self {
        let project_profile = model
            .workspace
            .project(project)
            .and_then(|project| project.default_profile.clone());
        let default = model.profile_or_default(project_profile.as_ref());
        let default_id = default.map(|profile| profile.id.clone());
        let new_tab_keys = shortcut("tab.new", cx);
        let mut items: Vec<Item> = model
            .local_profiles()
            .filter(|profile| !profile.is_ssh())
            .map(|profile| Item {
                group: Group::Terminal,
                choice: Choice::Shell(profile.id.clone()),
                label: profile.name.clone(),
                icon: crate::icon_ids::profile(profile.icon.as_deref()),
                keys: (default_id.as_ref() == Some(&profile.id))
                    .then(|| new_tab_keys.clone())
                    .flatten(),
                quota: None,
            })
            .collect();
        items.extend(
            model
                .agents
                .registry()
                .specs()
                .iter()
                .filter(|spec| spec.launchable)
                .map(|spec| Item {
                    group: Group::Agent,
                    choice: Choice::Agent(spec.id.clone()),
                    label: spec.label.clone(),
                    icon: crate::icon_ids::agent(&spec.icon),
                    keys: actions::agent_launch_action(spec.id.as_str())
                        .and_then(|action| shortcut(action.id, cx)),
                    quota: model.quota(&spec.id).cloned(),
                }),
        );
        if panel {
            items.extend(PANEL_ACTIONS.into_iter().filter_map(|id| {
                let spec = actions::find(id)?;
                Some(Item {
                    group: Group::Panel,
                    choice: Choice::Action(spec.id),
                    label: spec.label.to_owned(),
                    icon: actions::icon(spec.id),
                    keys: shortcut(spec.id, cx),
                    quota: None,
                })
            }));
        }
        Self {
            default_profile: default.map(|profile| profile.name.clone()),
            items,
        }
    }

    /// Agentes lanzables, para los botones del pie.
    pub(crate) fn agents(&self) -> impl Iterator<Item = (&AgentKind, &Item)> {
        self.items.iter().filter_map(|item| match &item.choice {
            Choice::Agent(kind) => Some((kind, item)),
            _ => None,
        })
    }
}

/// Índices de `items` que encajan con `query`: por grupo y, dentro de cada
/// uno, de mejor a peor coincidencia (sin filtro, en su orden).
pub(crate) fn filter(items: &[Item], query: &str) -> Vec<usize> {
    let query = query.trim();
    let mut scored: Vec<(Group, i32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            crate::fuzzy::score(query, &item.label).map(|hit| (item.group, hit.score, index))
        })
        .collect();
    // Estable: a igualdad, el orden original.
    scored.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    scored.into_iter().map(|(_, _, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(group: Group, label: &str) -> Item {
        Item {
            group,
            choice: Choice::Action("pane.close"),
            label: label.to_owned(),
            icon: "",
            keys: None,
            quota: None,
        }
    }

    fn sample() -> Vec<Item> {
        vec![
            item(Group::Terminal, "PowerShell"),
            item(Group::Terminal, "Ubuntu"),
            item(Group::Agent, "Claude Code"),
            item(Group::Agent, "Codex"),
            item(Group::Panel, "Cerrar panel"),
        ]
    }

    #[test]
    fn without_query_everything_in_order() {
        assert_eq!(filter(&sample(), "  "), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn query_keeps_groups_and_drops_misses() {
        let hits = filter(&sample(), "co");
        let labels: Vec<_> = hits.iter().map(|&i| sample()[i].label.clone()).collect();
        assert!(labels.contains(&"Codex".to_owned()));
        assert!(!labels.contains(&"Ubuntu".to_owned()));
        let groups: Vec<_> = hits.iter().map(|&i| sample()[i].group).collect();
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted);
    }

    #[test]
    fn groups_have_titles() {
        assert_eq!(Group::Terminal.title(), "Terminal");
        assert_eq!(Group::Agent.title(), "Agente");
        assert_eq!(Group::Panel.title(), "Panel");
    }
}
