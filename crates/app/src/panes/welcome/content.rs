//! Qué ofrece la bienvenida: acción principal, secciones y lo que hace cada
//! tarjeta. Se resuelve en cada render a partir del modelo.

use axf_agents::AgentKind;
use axf_config::{Profile, ProfileId};
use axf_ui::gpui::{App, SharedString};
use axf_ui::icons;

use crate::actions;
use crate::model::AppModel;
use crate::right_dock::header::HeaderContext;
use crate::titlebar::shortcut;

/// Perfiles que se enseñan; con más, «Ver todos» abre el lanzador.
const MAX_PROFILES: usize = 6;
/// Acciones de la sección «Atajos» con un proyecto sin terminales.
const PROJECT_ACTIONS: &[(&str, &str)] = &[
    ("palette.open", "Paleta"),
    ("pane.split_right", "Dividir"),
    ("sidebar.toggle", "Barra lateral"),
    ("settings.open", "Ajustes"),
];
/// Las mismas en un panel vacío junto a otros.
const PANE_ACTIONS: &[(&str, &str)] = &[
    ("pane.close", "Cerrar panel"),
    ("palette.open", "Paleta"),
    ("pane.split_right", "Dividir"),
];
/// Orígenes del primer proyecto: acción, título, explicación e icono.
const SOURCES: &[(&str, &str, &str, &str)] = &[
    (
        "project.add",
        "Carpeta local",
        "Una carpeta de este equipo.",
        icons::FOLDER,
    ),
    (
        "project.add_wsl",
        "Carpeta de WSL",
        "Una carpeta de una distribución de Linux.",
        icons::BRAND_LINUX,
    ),
    (
        "project.add_ssh",
        "Carpeta por SSH",
        "Una carpeta de un servidor remoto.",
        icons::SERVER,
    ),
];

/// Qué hace una tarjeta. Identifica también la selección, que así sobrevive
/// a los cambios de perfiles o agentes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// Terminal con el perfil por defecto (sin proyectos, en la carpeta
    /// personal).
    NewTerminal,
    /// Terminal con este perfil.
    Shell(ProfileId),
    /// Este agente.
    Agent(AgentKind),
    /// La acción con este id del registro.
    Action(&'static str),
    /// El lanzador, con todos los perfiles.
    Launcher,
}

/// Segunda línea de una tarjeta.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Detail {
    None,
    /// Comando o host, en mono.
    Command(SharedString),
    /// Texto o atajo.
    Text(SharedString),
    /// Cuota usada del agente, 0–1.
    Quota(f32),
}

/// Lo que hará Enter: verbo, objeto (destacado) y complemento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Outcome {
    pub(super) verb: &'static str,
    pub(super) object: SharedString,
    pub(super) tail: SharedString,
}

/// Una tarjeta, píldora o botón.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) target: Target,
    pub(super) label: SharedString,
    pub(super) detail: Detail,
    pub(super) icon: &'static str,
    pub(super) keys: Option<SharedString>,
    pub(super) outcome: Outcome,
}

/// Cómo se pinta una sección.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// Rejilla de tarjetas con icono y dos líneas.
    Tiles,
    /// Tarjetas grandes con explicación (orígenes del primer proyecto).
    Sources,
    /// Píldoras con su tecla.
    Pills,
}

/// Grupo de tarjetas.
#[derive(Clone, Debug)]
pub(super) struct Section {
    /// Vacío: sin cabecera.
    pub(super) title: &'static str,
    pub(super) layout: Layout,
    /// Total, aunque no se enseñen todos (`None`: no se cuenta).
    pub(super) total: Option<usize>,
    /// «Ver todos», si la sección está recortada.
    pub(super) more: Option<Item>,
    pub(super) items: Vec<Item>,
}

/// Proyecto en el que se abre.
#[derive(Clone, Debug)]
pub(super) struct Place {
    pub(super) context: HeaderContext,
    pub(super) icon: &'static str,
    pub(super) branch: Option<SharedString>,
    pub(super) changes: usize,
}

/// Variante de la pantalla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// No hay proyectos.
    First,
    /// El proyecto actual no tiene terminales.
    Project,
    /// Panel vacío junto a otros con pestañas.
    Pane,
}

/// Todo lo que se pinta.
#[derive(Clone, Debug)]
pub(super) struct Content {
    pub(super) kind: Kind,
    pub(super) place: Option<Place>,
    /// «Nueva terminal».
    pub(super) terminal: Item,
    /// Perfil que abre [`Self::terminal`].
    pub(super) profile: Option<SharedString>,
    pub(super) sections: Vec<Section>,
}

impl Content {
    pub(super) fn of(model: &AppModel, cx: &App) -> Self {
        let current = model.workspace.current_project();
        let project = current.and_then(|id| model.workspace.project(id));
        let default = model
            .profile_or_default(project.and_then(|project| project.default_profile.as_ref()))
            .cloned();
        let profile = default
            .as_ref()
            .map(|profile| SharedString::from(profile.name.clone()));
        let tail: SharedString = match project {
            Some(project) => format!("en {}", project.name).into(),
            None => "en tu carpeta personal".into(),
        };
        let terminal = Item {
            target: Target::NewTerminal,
            label: "Nueva terminal".into(),
            detail: Detail::None,
            icon: icons::TERMINAL,
            keys: shortcut("tab.new", cx).map(Into::into),
            outcome: Outcome {
                verb: "Abrir",
                object: profile.clone().unwrap_or_else(|| "una terminal".into()),
                tail: tail.clone(),
            },
        };
        let (Some(id), Some(_)) = (current, project) else {
            return Self {
                kind: Kind::First,
                place: None,
                terminal,
                profile,
                sections: vec![sources(cx)],
            };
        };
        let kind = if model.workspace.project_has_tabs(id) {
            Kind::Pane
        } else {
            Kind::Project
        };
        let other = |profile: &&Profile| {
            default
                .as_ref()
                .is_none_or(|default| default.id != profile.id)
        };
        let local: Vec<Item> = model
            .local_profiles()
            .filter(other)
            .map(|profile| profile_item(profile, "Abrir", &tail))
            .collect();
        let mut sections = vec![agents(model, &tail, cx), profiles(local)];
        // En un panel dividido manda lo local: los hosts están en el proyecto.
        if kind == Kind::Project {
            sections.push(tiles(
                "SSH",
                model
                    .ssh_profiles()
                    .filter(other)
                    .map(|profile| profile_item(profile, "Conectar con", &"".into()))
                    .collect(),
            ));
        }
        sections.push(shortcuts(
            if kind == Kind::Pane {
                PANE_ACTIONS
            } else {
                PROJECT_ACTIONS
            },
            cx,
        ));
        sections.retain(|section| !section.items.is_empty());
        Self {
            kind,
            place: place(model, id),
            terminal,
            profile,
            sections,
        }
    }

    /// Todo lo elegible en orden de lectura; el primero es la selección
    /// inicial. En la primera vez manda añadir un proyecto y la terminal
    /// queda al final.
    pub(super) fn items(&self) -> Vec<&Item> {
        let sections = self
            .sections
            .iter()
            .flat_map(|section| section.more.iter().chain(&section.items));
        let terminal = std::iter::once(&self.terminal);
        if self.kind == Kind::First {
            sections.chain(terminal).collect()
        } else {
            terminal.chain(sections).collect()
        }
    }
}

fn place(model: &AppModel, id: axf_workspace::ProjectId) -> Option<Place> {
    let context = HeaderContext::for_project(model, Some(id))?;
    let icon = model.workspace.project(id).map(|project| {
        if matches!(project.host, axf_workspace::ProjectHost::Ssh { .. }) {
            icons::SERVER
        } else {
            icons::FOLDER
        }
    })?;
    Some(Place {
        context,
        icon,
        branch: model.git_branch(id).map(Into::into),
        changes: model
            .git_decorations(id)
            .map_or(0, |decorations| decorations.changed_count()),
    })
}

fn tiles(title: &'static str, items: Vec<Item>) -> Section {
    Section {
        title,
        layout: Layout::Tiles,
        total: Some(items.len()),
        more: None,
        items,
    }
}

fn agents(model: &AppModel, tail: &SharedString, cx: &App) -> Section {
    let items = model
        .agents
        .registry()
        .specs()
        .iter()
        .filter(|spec| spec.launchable)
        .map(|spec| {
            let keys: Option<SharedString> = actions::agent_launch_action(spec.id.as_str())
                .and_then(|action| shortcut(action.id, cx))
                .map(Into::into);
            let detail = match (model.quota(&spec.id), &keys) {
                (Some(quota), _) => Detail::Quota(quota.used),
                (None, Some(keys)) => Detail::Text(keys.clone()),
                (None, None) => Detail::None,
            };
            Item {
                target: Target::Agent(spec.id.clone()),
                label: spec.label.clone().into(),
                detail,
                icon: crate::icon_ids::agent(&spec.icon),
                keys,
                outcome: Outcome {
                    verb: "Abrir",
                    object: spec.label.clone().into(),
                    tail: tail.clone(),
                },
            }
        })
        .collect();
    tiles("Agentes", items)
}

fn profile_item(profile: &Profile, verb: &'static str, tail: &SharedString) -> Item {
    let command = match &profile.ssh {
        Some(target) => target.label(),
        None => short_command(&profile.command),
    };
    Item {
        target: Target::Shell(profile.id.clone()),
        label: profile.name.clone().into(),
        detail: Detail::Command(command.into()),
        icon: crate::icon_ids::profile(profile.icon.as_deref()),
        keys: None,
        outcome: Outcome {
            verb,
            object: profile.name.clone().into(),
            tail: tail.clone(),
        },
    }
}

/// Perfiles locales, recortados a [`MAX_PROFILES`].
fn profiles(mut items: Vec<Item>) -> Section {
    let total = items.len();
    let more = (total > MAX_PROFILES).then(|| Item {
        target: Target::Launcher,
        label: "Ver todos".into(),
        detail: Detail::None,
        icon: icons::SEARCH,
        keys: None,
        outcome: Outcome {
            verb: "Ver",
            object: "todos los perfiles".into(),
            tail: "en el lanzador".into(),
        },
    });
    items.truncate(MAX_PROFILES);
    Section {
        more,
        total: Some(total),
        ..tiles("Otros perfiles", items)
    }
}

/// Atajos que además se pueden pulsar.
fn shortcuts(list: &[(&'static str, &'static str)], cx: &App) -> Section {
    let items = list
        .iter()
        .filter_map(|(id, label)| {
            let spec = actions::find(id)?;
            Some(Item {
                target: Target::Action(spec.id),
                label: (*label).into(),
                detail: Detail::None,
                icon: actions::icon(spec.id),
                keys: shortcut(spec.id, cx).map(Into::into),
                outcome: Outcome {
                    verb: spec.label,
                    object: "".into(),
                    tail: "".into(),
                },
            })
        })
        .collect();
    Section {
        title: "Atajos",
        layout: Layout::Pills,
        total: None,
        more: None,
        items,
    }
}

fn sources(cx: &App) -> Section {
    let items = SOURCES
        .iter()
        .filter_map(|(id, label, help, icon)| {
            let spec = actions::find(id).filter(|spec| spec.available())?;
            Some(Item {
                target: Target::Action(spec.id),
                label: (*label).into(),
                detail: Detail::Text((*help).into()),
                icon,
                keys: shortcut(spec.id, cx).map(Into::into),
                outcome: Outcome {
                    verb: "Elegir",
                    object: label
                        .to_lowercase()
                        .replace("wsl", "WSL")
                        .replace("ssh", "SSH")
                        .into(),
                    tail: "".into(),
                },
            })
        })
        .collect();
    Section {
        title: "",
        layout: Layout::Sources,
        total: None,
        more: None,
        items,
    }
}

/// Comando abreviado para la tarjeta: nombre del ejecutable sin ruta ni
/// `.exe`, seguido de sus argumentos.
fn short_command(command: &str) -> String {
    let command = command.trim();
    let (program, rest) = match command.strip_prefix('"') {
        Some(quoted) => match quoted.split_once('"') {
            Some((program, rest)) => (program, rest),
            None => (quoted, ""),
        },
        None => command
            .split_once(char::is_whitespace)
            .unwrap_or((command, "")),
    };
    let name = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let name = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    let rest = rest.trim();
    if rest.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {rest}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> Item {
        Item {
            target: Target::Shell(ProfileId::from(name)),
            label: name.to_owned().into(),
            detail: Detail::None,
            icon: icons::TERMINAL,
            keys: None,
            outcome: Outcome {
                verb: "Abrir",
                object: name.to_owned().into(),
                tail: "".into(),
            },
        }
    }

    fn content(kind: Kind, profile_count: usize) -> Content {
        let list = (0..profile_count).map(|n| item(&n.to_string())).collect();
        Content {
            kind,
            place: None,
            terminal: Item {
                target: Target::NewTerminal,
                ..item("terminal")
            },
            profile: None,
            sections: vec![profiles(list)],
        }
    }

    #[test]
    fn every_welcome_action_exists_in_the_registry() {
        let ids = PROJECT_ACTIONS
            .iter()
            .chain(PANE_ACTIONS)
            .map(|(id, _)| *id)
            .chain(SOURCES.iter().map(|(id, ..)| *id));
        for id in ids {
            assert!(actions::find(id).is_some(), "acción desconocida: {id}");
        }
    }

    #[test]
    fn long_profile_lists_offer_the_launcher() {
        let short = profiles((0..MAX_PROFILES).map(|n| item(&n.to_string())).collect());
        assert!(short.more.is_none());
        let long = profiles((0..9).map(|n| item(&n.to_string())).collect());
        assert_eq!(long.items.len(), MAX_PROFILES);
        assert_eq!(long.total, Some(9));
        assert_eq!(long.more.map(|more| more.target), Some(Target::Launcher));
    }

    #[test]
    fn the_first_item_is_the_main_action() {
        let project = content(Kind::Project, 2);
        assert_eq!(project.items()[0].target, Target::NewTerminal);
        let first = content(Kind::First, 2);
        assert_ne!(first.items()[0].target, Target::NewTerminal);
        assert_eq!(first.items()[2].target, Target::NewTerminal);
    }

    #[test]
    fn short_command_drops_paths_and_extensions() {
        assert_eq!(
            short_command(r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#),
            "pwsh -NoLogo"
        );
        assert_eq!(
            short_command(r"C:\Windows\System32\wsl.exe -d Ubuntu"),
            "wsl -d Ubuntu"
        );
        assert_eq!(short_command("/usr/bin/bash"), "bash");
        assert_eq!(short_command("cmd"), "cmd");
    }
}
