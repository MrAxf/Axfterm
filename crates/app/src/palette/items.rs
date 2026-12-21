//! Elementos de la paleta: de dónde salen (terminales, acciones, agentes,
//! perfiles y temas), su tipo y el prefijo que acota la búsqueda a ese tipo.

use axf_ui::components::TabStatus;
use axf_ui::gpui::{Context, Entity, Hsla, SharedString};
use axf_ui::{icons, theme};

use super::{Palette, PaletteCommand};
use crate::actions;
use crate::keymap::ActiveKeymap;
use crate::model::AppModel;
use crate::tab_info;

/// Tipo de un elemento: ordena las secciones, da la etiqueta y el ámbito.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Terminal,
    Action,
    Agent,
    Profile,
    Theme,
}

/// Tabla de tipos: orden de secciones y de ámbitos, etiqueta de la sección,
/// etiqueta corta de la fila y prefijo que activa el ámbito al escribirlo.
const KINDS: [(Kind, &str, &str, char); 5] = [
    (Kind::Terminal, "Terminales", "Terminal", '@'),
    (Kind::Action, "Acciones", "Acción", '>'),
    (Kind::Agent, "Agentes", "Agente", '#'),
    (Kind::Profile, "Perfiles", "Perfil", '+'),
    (Kind::Theme, "Temas", "Tema", '~'),
];

impl Kind {
    /// Todos, en el orden de las secciones y de las píldoras de ámbito.
    pub(super) const ALL: [Kind; 5] = [
        Kind::Terminal,
        Kind::Action,
        Kind::Agent,
        Kind::Profile,
        Kind::Theme,
    ];

    fn row(self) -> (Kind, &'static str, &'static str, char) {
        KINDS
            .into_iter()
            .find(|(kind, ..)| *kind == self)
            .unwrap_or(KINDS[0])
    }

    /// Nombre de la sección y del ámbito.
    pub(super) fn label(self) -> &'static str {
        self.row().1
    }

    /// Etiqueta corta de una fila en una lista mezclada.
    pub(super) fn tag(self) -> &'static str {
        self.row().2
    }

    /// Prefijo que acota la búsqueda a este tipo.
    pub(super) fn prefix(self) -> char {
        self.row().3
    }

    /// Tipo cuyo prefijo abre `text`, y el resto del texto.
    pub(super) fn split_prefix(text: &str) -> Option<(Kind, &str)> {
        let first = text.chars().next()?;
        let kind = Self::ALL.into_iter().find(|kind| kind.prefix() == first)?;
        Some((kind, text[first.len_utf8()..].trim_start()))
    }

    /// Sin consulta y en «Todo», cuántos se enseñan de la sección. Las
    /// terminales van todas: son a lo que más se salta.
    pub(super) fn group_limit(self) -> usize {
        match self {
            Kind::Terminal => usize::MAX,
            _ => 5,
        }
    }
}

/// Un elemento de la paleta.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) kind: Kind,
    pub(super) label: String,
    pub(super) detail: Option<String>,
    /// El detalle es un comando: va en monoespaciada.
    pub(super) mono: bool,
    pub(super) icon: &'static str,
    pub(super) keys: Option<String>,
    pub(super) status: Option<TabStatus>,
    /// La terminal enfocada o el tema en uso.
    pub(super) current: bool,
    /// Fondo, texto y acento de un tema.
    pub(super) swatches: Option<[Hsla; 3]>,
    /// Qué hará `enter`, para el pie.
    pub(super) outcome: SharedString,
    pub(super) command: PaletteCommand,
}

impl Item {
    /// Texto en el que se busca: la etiqueta y el detalle.
    pub(super) fn haystack(&self) -> String {
        match &self.detail {
            Some(detail) => format!("{} {detail}", self.label),
            None => self.label.clone(),
        }
    }
}

/// Convierte índices de caracteres en rangos de bytes contiguos para resaltar.
pub(super) fn highlight_ranges(text: &str, indices: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (char_index, (byte, ch)) in text.char_indices().enumerate() {
        if !indices.contains(&char_index) {
            continue;
        }
        let end = byte + ch.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == byte => last.end = end,
            _ => ranges.push(byte..end),
        }
    }
    ranges
}

pub(super) fn collect(model: &Entity<AppModel>, cx: &Context<'_, Palette>) -> Vec<Item> {
    let model = model.read(cx);
    let keymap = cx.try_global::<ActiveKeymap>();
    let focused = model.workspace.focused().tab;
    let here = model
        .workspace
        .current_project()
        .and_then(|id| model.workspace.project(id))
        .map(|project| project.name.clone())
        .unwrap_or_default();
    let mut items = Vec::new();
    for project in model.workspace.projects() {
        for tab in model.workspace.tabs_of_project(project.id) {
            let Some(data) = model.workspace.tab(tab) else {
                continue;
            };
            let entry = tab_info::entry(model, tab, data, cx);
            let detail = match &entry.agent {
                Some(agent) => format!("{} · {}", project.name, agent.label),
                None => project.name.clone(),
            };
            items.push(Item {
                kind: Kind::Terminal,
                label: entry.title.clone(),
                detail: Some(detail),
                mono: false,
                icon: tab_info::icon(&entry),
                keys: None,
                status: tab_info::status(&entry),
                current: focused == Some(tab),
                swatches: None,
                outcome: format!("Ir a la terminal en {}", project.name).into(),
                command: PaletteCommand::Tab(tab),
            });
        }
    }
    for spec in actions::REGISTRY.iter().filter(|spec| spec.available()) {
        // Los agentes tienen su propia sección.
        if spec.id == "palette.open" || spec.id.starts_with("agents.open_") {
            continue;
        }
        items.push(Item {
            kind: Kind::Action,
            label: spec.label.to_owned(),
            detail: None,
            mono: false,
            icon: actions::icon(spec.id),
            keys: keymap.and_then(|keymap| keymap.0.display_for(spec.id)),
            status: None,
            current: false,
            swatches: None,
            outcome: "Ejecutar la acción".into(),
            command: PaletteCommand::Action(spec),
        });
    }
    for spec in model
        .agents
        .registry()
        .specs()
        .iter()
        .filter(|spec| spec.launchable)
    {
        let keys = actions::agent_launch_action(spec.id.as_str())
            .and_then(|action| keymap.and_then(|keymap| keymap.0.display_for(action.id)));
        items.push(Item {
            kind: Kind::Agent,
            label: format!("Abrir agente: {}", spec.label),
            detail: Some(spec.command.clone()),
            mono: true,
            icon: crate::icon_ids::agent(&spec.icon),
            keys,
            status: None,
            current: false,
            swatches: None,
            outcome: format!("Abrir en {here}").into(),
            command: PaletteCommand::Agent(spec.id.clone()),
        });
    }
    for profile in model.profiles() {
        let label = match profile.ssh_host() {
            Some(_) => format!("Nueva terminal: {} (SSH)", profile.name),
            None => format!("Nueva terminal: {}", profile.name),
        };
        items.push(Item {
            kind: Kind::Profile,
            label,
            detail: Some(profile.command.clone()),
            mono: true,
            icon: crate::icon_ids::profile(profile.icon.as_deref()),
            keys: None,
            status: None,
            current: false,
            swatches: None,
            outcome: format!("Nueva terminal en {here}").into(),
            command: PaletteCommand::Profile(profile.id.clone()),
        });
    }
    let in_use = &theme::state(cx).theme.meta.name;
    for theme in &model.themes.themes {
        items.push(Item {
            kind: Kind::Theme,
            label: format!("Tema: {}", theme.meta.name),
            detail: Some(theme.meta.variant.label().to_owned()),
            mono: false,
            icon: icons::PALETTE,
            keys: None,
            status: None,
            current: &theme.meta.name == in_use,
            swatches: Some([theme.ui.background, theme.ui.text, theme.ui.accent]),
            outcome: "Aplicar el tema".into(),
            command: PaletteCommand::Theme(theme.meta.name.clone()),
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::{Kind, highlight_ranges};

    #[test]
    fn highlights_merge_contiguous_characters_into_byte_ranges() {
        assert_eq!(highlight_ranges("claude", &[0, 1, 2]), vec![0..3]);
        // «ó» ocupa dos bytes: los índices son de carácter, los rangos de byte.
        assert_eq!(highlight_ranges("atención", &[0, 5, 6]), vec![0..1, 5..8]);
        assert!(highlight_ranges("pwsh", &[]).is_empty());
    }

    #[test]
    fn a_leading_prefix_picks_the_scope_and_is_removed() {
        assert_eq!(Kind::split_prefix(">  git"), Some((Kind::Action, "git")));
        assert_eq!(Kind::split_prefix("~"), Some((Kind::Theme, "")));
        assert_eq!(
            Kind::split_prefix("@claude"),
            Some((Kind::Terminal, "claude"))
        );
        assert_eq!(Kind::split_prefix("git >"), None);
        assert_eq!(Kind::split_prefix(""), None);
    }

    #[test]
    fn every_kind_has_its_own_prefix() {
        let mut prefixes: Vec<char> = Kind::ALL.iter().map(|kind| kind.prefix()).collect();
        prefixes.sort_unstable();
        prefixes.dedup();
        assert_eq!(prefixes.len(), Kind::ALL.len());
    }
}
