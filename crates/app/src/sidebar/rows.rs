//! Filas de la sidebar: modelo puro derivado del workspace y del estado de
//! agentes. La vista solo pinta lo que sale de aquí.

use std::time::{Duration, SystemTime};

use axf_agents::{AgentState, AttentionKind};
use axf_workspace::{ProjectId, Tab, TabId, Workspace};

use super::detail::{TabActivity, format_ago};

/// Filtro por tipo de terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarFilter {
    /// Todas las terminales.
    #[default]
    All,
    /// Solo pestañas con algún agente.
    Agents,
    /// Solo pestañas sin agentes.
    Shells,
}

/// Agente dominante de una pestaña, ya resuelto para pintar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentBadge {
    /// Nombre visible («Claude Code»).
    pub(crate) label: String,
    /// Id de icono (`brand/claude`).
    pub(crate) icon: String,
    /// Estado dominante.
    pub(crate) state: AgentState,
    /// Mensaje del agente (motivo de la atención, progreso…).
    pub(crate) message: Option<String>,
    /// Número de agentes en la pestaña.
    pub(crate) count: usize,
    /// Motivo de la atención, si la pide.
    pub(crate) attention: Option<AttentionKind>,
    /// Progreso 0–100 reportado.
    pub(crate) progress: Option<u8>,
    /// Inicio de la sesión dominante.
    pub(crate) started_at: SystemTime,
    /// Última actividad o reporte de la sesión dominante.
    pub(crate) last_activity: SystemTime,
}

impl AgentBadge {
    /// Tiempo a mostrar: solo mientras trabaja o espera (después confunde).
    pub(crate) fn elapsed(&self, now: SystemTime) -> Option<String> {
        matches!(self.state, AgentState::Working | AgentState::NeedsAttention)
            .then(|| now.duration_since(self.started_at).ok())
            .flatten()
            .map(format_elapsed)
    }

    /// Última actividad relativa; se omite mientras trabaja (ya se ve el
    /// tiempo en curso).
    pub(crate) fn ago(&self, now: SystemTime) -> Option<String> {
        (self.state != AgentState::Working)
            .then(|| now.duration_since(self.last_activity).ok())
            .flatten()
            .map(format_ago)
    }
}

/// `45 s`, `4:12`, `1:02:03`.
pub(crate) fn format_elapsed(elapsed: Duration) -> String {
    let total = elapsed.as_secs();
    let (hours, minutes, seconds) = (total / 3600, (total / 60) % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else if minutes > 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{seconds} s")
    }
}

/// Datos de una pestaña para la sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabEntry {
    /// Pestaña.
    pub(crate) tab: TabId,
    /// Título visible.
    pub(crate) title: String,
    /// Id de icono del perfil.
    pub(crate) icon: String,
    /// Agente dominante, si hay alguno.
    pub(crate) agent: Option<AgentBadge>,
    /// Actividad del proceso de la terminal.
    pub(crate) activity: TabActivity,
    /// Nombre del perfil, si difiere del título.
    pub(crate) profile: Option<String>,
    /// Directorio actual relativo a la raíz del proyecto, si difiere.
    pub(crate) cwd: Option<String>,
}

impl TabEntry {
    /// `true` si el proceso de la terminal terminó.
    pub(crate) fn exited(&self) -> bool {
        self.activity.is_ended()
    }
}

/// Una fila de la sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SidebarRow {
    /// Cabecera de proyecto.
    Project {
        /// Proyecto.
        id: ProjectId,
        /// Nombre visible.
        name: String,
        /// Distro WSL o host SSH; `None` en proyectos locales.
        host: Option<String>,
        /// Icono según el host (carpeta, Linux o servidor).
        icon: &'static str,
        /// Es el proyecto actual: sus paneles son los que se ven.
        current: bool,
        /// Desplegado.
        expanded: bool,
        /// Pestañas visibles bajo el proyecto con el filtro actual.
        count: usize,
        /// Estado de agente más urgente entre sus pestañas.
        urgent: Option<AgentState>,
    },
    /// Terminal bajo un proyecto.
    Tab {
        /// Proyecto al que pertenece.
        project: ProjectId,
        /// Datos de la pestaña.
        entry: TabEntry,
        /// Es la pestaña enfocada.
        active: bool,
    },
}

impl SidebarRow {
    /// Clave estable para ids de elementos y selección por teclado.
    pub(crate) fn key(&self) -> RowKey {
        match self {
            Self::Project { id, .. } => RowKey::Project(*id),
            Self::Tab { entry, .. } => RowKey::Tab(entry.tab),
        }
    }
}

/// Identidad de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowKey {
    /// Cabecera de proyecto.
    Project(ProjectId),
    /// Terminal.
    Tab(TabId),
}

/// Construye las filas visibles.
///
/// - El orden de proyectos es el del workspace; dentro de cada proyecto, el
///   de la sidebar (reordenable), salvo en el filtro Agentes, donde manda la
///   urgencia.
/// - Un proyecto sin pestañas visibles solo aparece en el filtro Todo (para
///   poder abrir terminales en él).
pub(crate) fn build_rows(
    workspace: &Workspace,
    entry: impl Fn(TabId, &Tab) -> TabEntry,
    filter: SidebarFilter,
) -> Vec<SidebarRow> {
    let focused = workspace.focused().tab;
    let mut rows = Vec::new();
    for project in workspace.projects() {
        let mut entries: Vec<TabEntry> = workspace
            .sidebar_tabs_of_project(project.id)
            .into_iter()
            .filter_map(|tab_id| workspace.tab(tab_id).map(|tab| entry(tab_id, tab)))
            .filter(|entry| match filter {
                SidebarFilter::All => true,
                SidebarFilter::Agents => entry.agent.is_some(),
                SidebarFilter::Shells => entry.agent.is_none(),
            })
            .collect();
        if filter == SidebarFilter::Agents {
            entries.sort_by_key(|entry| {
                std::cmp::Reverse(
                    entry
                        .agent
                        .as_ref()
                        .map_or(0, |agent| agent.state.priority()),
                )
            });
        }
        let show_empty = filter == SidebarFilter::All;
        if entries.is_empty() && !show_empty {
            continue;
        }
        let urgent = entries
            .iter()
            .filter_map(|entry| entry.agent.as_ref().map(|agent| agent.state))
            .max_by_key(|state| state.priority());
        let expanded = filter == SidebarFilter::Agents || workspace.is_expanded(project.id);
        rows.push(SidebarRow::Project {
            id: project.id,
            name: project.name.clone(),
            host: project
                .host
                .is_remote()
                .then(|| project.host.label().to_owned()),
            icon: host_icon(&project.host),
            current: workspace.current_project() == Some(project.id),
            expanded,
            count: entries.len(),
            urgent,
        });
        if expanded {
            rows.extend(entries.into_iter().map(|entry| SidebarRow::Tab {
                project: project.id,
                active: focused == Some(entry.tab),
                entry,
            }));
        }
    }
    rows
}

/// Estado de agente que merece un punto en un proyecto plegado (o en el raíl):
/// el más urgente, salvo los inactivos y detenidos, que se ven al desplegar.
pub(crate) fn urgent_dot(states: impl IntoIterator<Item = AgentState>) -> Option<AgentState> {
    states
        .into_iter()
        .filter(|state| !matches!(state, AgentState::Idle | AgentState::Stopped))
        .max_by_key(|state| state.priority())
}

/// Índice del bloque de proyecto que contiene la fila `key`: la lista pinta
/// un hijo por proyecto, con sus terminales dentro.
pub(crate) fn block_index(rows: &[SidebarRow], key: RowKey) -> Option<usize> {
    let position = rows.iter().position(|row| row.key() == key)?;
    rows[..=position]
        .iter()
        .filter(|row| matches!(row, SidebarRow::Project { .. }))
        .count()
        .checked_sub(1)
}

/// Icono de la fila de un proyecto según dónde viven sus archivos.
pub(crate) fn host_icon(host: &axf_workspace::ProjectHost) -> &'static str {
    match host {
        axf_workspace::ProjectHost::Local => axf_ui::icons::FOLDER,
        axf_workspace::ProjectHost::Wsl { .. } => axf_ui::icons::BRAND_LINUX,
        axf_workspace::ProjectHost::Ssh { .. } => axf_ui::icons::SERVER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_config::ProfileId;
    use axf_workspace::ProjectHost;

    struct Fixture {
        workspace: Workspace,
        api: ProjectId,
        web: ProjectId,
        shell: TabId,
        claude: TabId,
        codex: TabId,
    }

    fn fixture() -> Fixture {
        let dir = std::env::temp_dir();
        let mut workspace = Workspace::empty();
        let api_root = dir.join("axf-rows-api");
        let web_root = dir.join("axf-rows-web");
        std::fs::create_dir_all(&api_root).expect("dir");
        std::fs::create_dir_all(&web_root).expect("dir");
        let api = workspace
            .add_project(&api_root, ProjectHost::Local, None)
            .expect("api");
        let web = workspace
            .add_project(&web_root, ProjectHost::Local, None)
            .expect("web");
        let pwsh = ProfileId::new("pwsh");
        let shell = workspace
            .open_tab(api, pwsh.clone(), "pwsh", None)
            .expect("tab")
            .tab;
        let claude = workspace
            .open_tab(api, pwsh.clone(), "claude", None)
            .expect("tab")
            .tab;
        let codex = workspace
            .open_tab(web, pwsh, "codex", None)
            .expect("tab")
            .tab;
        Fixture {
            workspace,
            api,
            web,
            shell,
            claude,
            codex,
        }
    }

    fn entry_for(fx: &Fixture) -> impl Fn(TabId, &Tab) -> TabEntry + '_ {
        move |tab, data| {
            let state = if tab == fx.claude {
                Some(AgentState::NeedsAttention)
            } else if tab == fx.codex {
                Some(AgentState::Working)
            } else {
                None
            };
            TabEntry {
                tab,
                title: data.title.clone(),
                icon: "ui/terminal-2".into(),
                agent: state.map(|state| AgentBadge {
                    label: data.title.clone(),
                    icon: String::new(),
                    state,
                    message: None,
                    count: 1,
                    attention: None,
                    progress: None,
                    started_at: SystemTime::UNIX_EPOCH,
                    last_activity: SystemTime::UNIX_EPOCH,
                }),
                activity: TabActivity::Running { idle_for: None },
                profile: None,
                cwd: None,
            }
        }
    }

    #[test]
    fn the_dot_shows_the_most_urgent_state_that_matters() {
        use AgentState::{Finished, Idle, NeedsAttention, Stopped, Working};
        assert_eq!(urgent_dot([]), None);
        assert_eq!(urgent_dot([Idle, Stopped]), None);
        assert_eq!(urgent_dot([Idle, Finished]), Some(Finished));
        assert_eq!(
            urgent_dot([Working, NeedsAttention, Finished]),
            Some(NeedsAttention)
        );
    }

    fn tabs(rows: &[SidebarRow]) -> Vec<TabId> {
        rows.iter()
            .filter_map(|row| match row {
                SidebarRow::Tab { entry, .. } => Some(entry.tab),
                SidebarRow::Project { .. } => None,
            })
            .collect()
    }

    #[test]
    fn all_filter_lists_every_tab_grouped() {
        let fx = fixture();
        let rows = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::All);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].key(), RowKey::Project(fx.api));
        assert_eq!(tabs(&rows), vec![fx.shell, fx.claude, fx.codex]);
        match &rows[0] {
            SidebarRow::Project { urgent, count, .. } => {
                assert_eq!(*urgent, Some(AgentState::NeedsAttention));
                assert_eq!(*count, 2);
            }
            SidebarRow::Tab { .. } => panic!("cabecera esperada"),
        }
    }

    #[test]
    fn only_the_current_project_is_marked() {
        let mut fx = fixture();
        let current = |workspace: &Workspace, rows: Vec<SidebarRow>| {
            let marked: Vec<_> = rows
                .iter()
                .filter_map(|row| match row {
                    SidebarRow::Project {
                        id, current: true, ..
                    } => Some(*id),
                    _ => None,
                })
                .collect();
            assert_eq!(marked, Vec::from_iter(workspace.current_project()));
            marked
        };
        let rows = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::All);
        assert_eq!(current(&fx.workspace, rows), vec![fx.web]);
        fx.workspace.select_project(fx.api).expect("proyecto");
        fx.workspace.set_expanded(fx.api, false).expect("proyecto");
        let rows = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::All);
        assert_eq!(current(&fx.workspace, rows), vec![fx.api]);
    }

    #[test]
    fn agents_and_shells_filters() {
        let fx = fixture();
        let agents = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::Agents);
        assert_eq!(tabs(&agents), vec![fx.claude, fx.codex]);
        let shells = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::Shells);
        assert_eq!(tabs(&shells), vec![fx.shell]);
        assert!(
            !shells
                .iter()
                .any(|row| row.key() == RowKey::Project(fx.web))
        );
    }

    #[test]
    fn collapsed_project_hides_tabs_but_keeps_urgency() {
        let mut fx = fixture();
        fx.workspace.set_expanded(fx.api, false).expect("proyecto");
        let rows = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::All);
        assert_eq!(tabs(&rows), vec![fx.codex]);
    }

    #[test]
    fn rows_map_to_their_project_block() {
        let fx = fixture();
        let rows = build_rows(&fx.workspace, entry_for(&fx), SidebarFilter::All);
        assert_eq!(block_index(&rows, RowKey::Project(fx.api)), Some(0));
        assert_eq!(block_index(&rows, RowKey::Tab(fx.claude)), Some(0));
        assert_eq!(block_index(&rows, RowKey::Tab(fx.codex)), Some(1));
        assert_eq!(block_index(&rows, RowKey::Tab(TabId::new(999))), None);
    }

    #[test]
    fn elapsed_is_compact() {
        assert_eq!(format_elapsed(Duration::from_secs(45)), "45 s");
        assert_eq!(format_elapsed(Duration::from_secs(252)), "4:12");
        assert_eq!(format_elapsed(Duration::from_secs(3723)), "1:02:03");
    }
}
