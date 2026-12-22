//! Registro único de acciones de la app.
//!
//! Cada acción se declara una sola vez en [`REGISTRY`]: de ahí salen los
//! atajos por defecto, la paleta de comandos y la validación de `[keymap]`.

use axf_ui::gpui;
use axf_ui::gpui::{Action, actions};
use axf_ui::icons;

actions!(
    axfterm,
    [
        Quit,
        ToggleSidebar,
        ToggleStatusBar,
        FocusSidebar,
        ToggleDock,
        MoveDockPanelUp,
        MoveDockPanelDown,
        ToggleNotifications,
        OpenLatestNotice,
        DismissNotices,
        FocusExplorer,
        RefreshExplorer,
        RevealInExplorer,
        FocusContainers,
        RefreshContainers,
        ToggleAllContainers,
        ComposeUp,
        ComposeDown,
        FocusPorts,
        RefreshPorts,
        ToggleAllPorts,
        FocusGit,
        RefreshGit,
        GitStageAll,
        GitCommit,
        GitOpenDiff,
        GitPush,
        GitPull,
        GitFetch,
        GitSync,
        GitSwitchBranch,
        GitCreateBranch,
        GitToggleTreeView,
        GitFocusGraph,
        GitToggleGraphScope,
        OpenPalette,
        AddProject,
        AddWslProject,
        AddSshProject,
        NextProject,
        PreviousProject,
        NewSshProfile,
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        RestartTab,
        RenameTab,
        ResetTabTitle,
        MoveTabNextPane,
        SplitRight,
        SplitDown,
        ClosePane,
        FocusLeft,
        FocusRight,
        FocusUp,
        FocusDown,
        NextAttention,
        OpenOpenCode,
        OpenCopilot,
        OpenClaudeCode,
        OpenAntigravity,
        OpenCodex,
        ShowAll,
        ShowAgents,
        ShowShells,
        NextTheme,
        OpenSettings,
        OpenConfig,
    ]
);

/// Navegación de la bienvenida: no se configura desde `[keymap]`.
pub(crate) mod welcome {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(welcome, [Up, Down, Left, Right, First, Activate]);
}

/// Acciones internas de la paleta: no se configuran desde `[keymap]`.
pub(crate) mod palette {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        palette,
        [Next, Previous, NextScope, PreviousScope, Accept, Cancel]
    );
}

/// Acciones internas del explorador de carpetas (WSL y SSH) y del cambio de
/// distro del diálogo WSL.
pub(crate) mod wsl {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        wsl,
        [Next, Previous, Descend, Ascend, NextDistro, PreviousDistro]
    );
}

/// Acciones internas: abrir los ajustes en una sección concreta. Las usan
/// los avisos de secciones desactivadas; no se configuran desde `[keymap]`.
pub(crate) mod settings_section {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(settings_section, [Containers, Ports, Git]);
}

/// Acciones internas del panel de ajustes.
pub(crate) mod settings {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        settings,
        [Cancel, Save, Search, NextSection, PreviousSection]
    );
}

/// Acciones internas del popover de notificaciones.
pub(crate) mod notifications {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        notifications,
        [
            Next,
            Previous,
            Activate,
            Dismiss,
            NextFilter,
            PreviousFilter,
            Cancel
        ]
    );
}

/// Acciones internas de la sidebar con foco (navegación por teclado).
pub(crate) mod sidebar {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        sidebar,
        [
            Next,
            Previous,
            Activate,
            Collapse,
            Expand,
            Escape,
            MoveUp,
            MoveDown,
            NewTerminal,
            Launch,
            Peek
        ]
    );
}

/// Acciones internas del explorador de archivos con foco.
pub(crate) mod explorer {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        explorer,
        [
            Next,
            Previous,
            First,
            Last,
            Activate,
            Collapse,
            Expand,
            OpenMenu,
            InsertPath,
            CopyPath,
            CopyRelativePath,
            Escape
        ]
    );
}

/// Acciones internas de la sección de contenedores con foco.
pub(crate) mod containers {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        containers,
        [
            Next, Previous, First, Last, Activate, Collapse, Expand, OpenMenu, Shell, StartStop,
            Restart, Remove, CopyId, OpenPort, Escape
        ]
    );
}

/// Acciones internas de la lista de la sección Git con foco.
pub(crate) mod git {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        git,
        [
            Next,
            Previous,
            First,
            Last,
            Activate,
            Collapse,
            Expand,
            OpenMenu,
            ToggleStage,
            Discard,
            OpenFile,
            Escape
        ]
    );
}

/// Acciones internas del asistente de commit (Conventional Commits).
pub(crate) mod commit {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        commit,
        [
            Next,
            Previous,
            Left,
            Right,
            NextIcon,
            PreviousIcon,
            FocusNext,
            FocusPrevious,
            Advance,
            Back,
            Confirm
        ]
    );
}

/// Acciones internas del asistente de perfiles SSH.
pub(crate) mod ssh_wizard {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        ssh_wizard,
        [
            Next,
            Previous,
            FocusNext,
            FocusPrevious,
            Advance,
            Back,
            Confirm
        ]
    );
}

/// Acciones internas de la sección de puertos con foco.
pub(crate) mod ports {
    use axf_ui::gpui;
    use axf_ui::gpui::actions;

    actions!(
        ports,
        [
            Next,
            Previous,
            First,
            Last,
            Activate,
            Collapse,
            Expand,
            OpenMenu,
            Kill,
            CopyUrl,
            GoToTerminal,
            Escape
        ]
    );
}

/// Contexto de teclado de la ventana: sus atajos valen también con una
/// terminal enfocada (la terminal es descendiente).
pub(crate) const WORKSPACE_CONTEXT: &str = "Workspace";
/// Contexto de la sidebar con foco.
pub(crate) const SIDEBAR_CONTEXT: &str = "Sidebar";
/// Contexto del explorador de archivos con foco.
pub(crate) const EXPLORER_CONTEXT: &str = "Explorer";
/// Contexto de la sección de contenedores con foco.
pub(crate) const CONTAINERS_CONTEXT: &str = "Containers";
/// Contexto de la sección de puertos con foco.
pub(crate) const PORTS_CONTEXT: &str = "Ports";
/// Contexto de la lista de la sección Git (no incluye el campo de commit).
pub(crate) const GIT_CONTEXT: &str = "GitList";
/// Contexto del grafo de commits de Git.
pub(crate) const GIT_GRAPH_CONTEXT: &str = "GitGraph";
/// Contexto del selector de ramas de Git.
pub(crate) const GIT_BRANCHES_CONTEXT: &str = "GitBranches";
/// Contexto del lanzador de terminales y agentes.
pub(crate) const LAUNCHER_CONTEXT: &str = "Launcher";
/// Contexto del asistente de commit de Git.
pub(crate) const GIT_COMMIT_CONTEXT: &str = "GitCommit";
/// Campos del asistente de commit: Tab y Ctrl+Enter ganan a los del campo
/// de varias líneas (sangrar y salto de línea).
pub(crate) const GIT_COMMIT_INPUT_CONTEXT: &str = "GitCommit > Input";
/// Contexto de la paleta de comandos.
pub(crate) const PALETTE_CONTEXT: &str = "Palette";
/// Contexto del diálogo de proyecto WSL.
pub(crate) const WSL_CONTEXT: &str = "WslProject";
/// Contexto del explorador de carpetas de WSL y SSH.
pub(crate) const FOLDER_BROWSER_CONTEXT: &str = "FolderBrowser";
/// Contexto del diálogo de proyecto SSH.
pub(crate) const SSH_CONTEXT: &str = "SshProject";
/// Contexto del asistente de perfiles SSH.
pub(crate) const SSH_WIZARD_CONTEXT: &str = "SshWizard";
/// Contexto del modal de login SSH.
pub(crate) const ASKPASS_CONTEXT: &str = "Askpass";
/// Contexto del panel de ajustes.
pub(crate) const SETTINGS_CONTEXT: &str = "Settings";
/// Contexto del diálogo para renombrar una pestaña.
pub(crate) const RENAME_CONTEXT: &str = "RenameTab";
/// Contexto del diálogo que confirma un cierre.
pub(crate) const CONFIRM_CLOSE_CONTEXT: &str = "ConfirmClose";
/// Contexto del popover de notificaciones.
pub(crate) const NOTIFICATIONS_CONTEXT: &str = "Notifications";
/// Contexto de la bienvenida (panel vacío con foco).
pub(crate) const WELCOME_CONTEXT: &str = "Welcome";

/// Una acción configurable.
#[derive(Debug)]
pub(crate) struct ActionSpec {
    /// Id estable usado en `[keymap]` (`"tab.new"`).
    pub(crate) id: &'static str,
    /// Etiqueta en la paleta.
    pub(crate) label: &'static str,
    /// Atajos por defecto, en sintaxis GPUI (`"ctrl-shift-t"`).
    pub(crate) keys: &'static [&'static str],
    /// Solo se registra en esta plataforma (`None` = todas).
    pub(crate) windows_only: bool,
    /// Constructor de la acción GPUI.
    pub(crate) build: fn() -> Box<dyn Action>,
}

impl ActionSpec {
    /// `true` si la acción existe en la plataforma actual.
    pub(crate) fn available(&self) -> bool {
        !self.windows_only || cfg!(windows)
    }
}

macro_rules! spec {
    ($id:literal, $label:literal, [$($key:literal),*], $action:expr) => {
        spec!($id, $label, [$($key),*], $action, false)
    };
    ($id:literal, $label:literal, [$($key:literal),*], $action:expr, $windows:expr) => {
        ActionSpec {
            id: $id,
            label: $label,
            keys: &[$($key),*],
            windows_only: $windows,
            build: || Box::new($action),
        }
    };
}

/// Todas las acciones configurables, en el orden de la paleta.
///
/// Los atajos por defecto exigen modificador y nunca usan `ctrl-c/d/z`, Tab,
/// Esc ni flechas solas: esas teclas pertenecen a la terminal.
pub(crate) static REGISTRY: &[ActionSpec] = &[
    spec!("tab.new", "Nueva terminal", ["ctrl-shift-t"], NewTab),
    spec!("tab.close", "Cerrar terminal", ["ctrl-shift-w"], CloseTab),
    spec!(
        "tab.next",
        "Siguiente terminal",
        ["ctrl-tab", "ctrl-pagedown"],
        NextTab
    ),
    spec!(
        "tab.previous",
        "Terminal anterior",
        ["ctrl-shift-tab", "ctrl-pageup"],
        PreviousTab
    ),
    spec!(
        "tab.restart",
        "Reiniciar terminal",
        ["ctrl-shift-r"],
        RestartTab
    ),
    spec!(
        "tab.rename",
        "Renombrar terminal…",
        ["ctrl-shift-n"],
        RenameTab
    ),
    spec!(
        "tab.reset_title",
        "Restaurar nombre de la terminal",
        [],
        ResetTabTitle
    ),
    spec!(
        "tab.move_next_pane",
        "Mover la terminal al siguiente panel",
        ["ctrl-shift-m"],
        MoveTabNextPane
    ),
    spec!(
        "pane.split_right",
        "Dividir a la derecha",
        ["ctrl-shift-d"],
        SplitRight
    ),
    spec!(
        "pane.split_down",
        "Dividir hacia abajo",
        ["ctrl-shift-e"],
        SplitDown
    ),
    spec!("pane.close", "Cerrar panel", ["ctrl-shift-x"], ClosePane),
    spec!(
        "pane.focus_left",
        "Enfocar el panel de la izquierda",
        ["ctrl-alt-left"],
        FocusLeft
    ),
    spec!(
        "pane.focus_right",
        "Enfocar el panel de la derecha",
        ["ctrl-alt-right"],
        FocusRight
    ),
    spec!(
        "pane.focus_up",
        "Enfocar el panel de arriba",
        ["ctrl-alt-up"],
        FocusUp
    ),
    spec!(
        "pane.focus_down",
        "Enfocar el panel de abajo",
        ["ctrl-alt-down"],
        FocusDown
    ),
    spec!(
        "agents.next_attention",
        "Ir al agente que necesita atención",
        ["ctrl-shift-a"],
        NextAttention
    ),
    spec!(
        "agents.open_opencode",
        "Abrir agente: OpenCode",
        ["ctrl-alt-shift-1"],
        OpenOpenCode
    ),
    spec!(
        "agents.open_copilot",
        "Abrir agente: Copilot",
        ["ctrl-alt-shift-2"],
        OpenCopilot
    ),
    spec!(
        "agents.open_claude_code",
        "Abrir agente: Claude Code",
        ["ctrl-alt-shift-3"],
        OpenClaudeCode
    ),
    spec!(
        "agents.open_agy",
        "Abrir agente: Antigravity",
        ["ctrl-alt-shift-4"],
        OpenAntigravity
    ),
    spec!(
        "agents.open_codex",
        "Abrir agente: Codex",
        ["ctrl-alt-shift-5"],
        OpenCodex
    ),
    spec!(
        "sidebar.toggle",
        "Mostrar u ocultar la barra lateral",
        ["ctrl-shift-b"],
        ToggleSidebar
    ),
    spec!(
        "statusbar.toggle",
        "Mostrar u ocultar la barra de estado",
        [],
        ToggleStatusBar
    ),
    spec!(
        "sidebar.focus",
        "Enfocar la barra lateral",
        ["ctrl-0"],
        FocusSidebar
    ),
    spec!(
        "dock.toggle",
        "Mostrar u ocultar el panel derecho",
        ["ctrl-alt-b"],
        ToggleDock
    ),
    spec!(
        "dock.move_panel_up",
        "Panel derecho: subir la sección activa en el raíl",
        [],
        MoveDockPanelUp
    ),
    spec!(
        "dock.move_panel_down",
        "Panel derecho: bajar la sección activa en el raíl",
        [],
        MoveDockPanelDown
    ),
    spec!(
        "notifications.toggle",
        "Notificaciones",
        [],
        ToggleNotifications
    ),
    spec!(
        "notifications.open_latest",
        "Ir al aviso más reciente",
        [],
        OpenLatestNotice
    ),
    spec!(
        "notifications.dismiss",
        "Descartar los avisos flotantes",
        [],
        DismissNotices
    ),
    spec!(
        "explorer.focus",
        "Explorador de archivos",
        ["ctrl-alt-shift-e"],
        FocusExplorer
    ),
    spec!(
        "explorer.refresh",
        "Refrescar el explorador de archivos",
        [],
        RefreshExplorer
    ),
    spec!(
        "explorer.reveal",
        "Mostrar la carpeta de la terminal en el explorador",
        [],
        RevealInExplorer
    ),
    spec!(
        "containers.focus",
        "Contenedores",
        ["ctrl-alt-shift-c"],
        FocusContainers
    ),
    spec!(
        "containers.refresh",
        "Refrescar los contenedores",
        [],
        RefreshContainers
    ),
    spec!(
        "containers.toggle_all",
        "Contenedores: ver todos o solo los del proyecto",
        [],
        ToggleAllContainers
    ),
    spec!(
        "containers.compose_up",
        "Levantar el Compose del proyecto",
        [],
        ComposeUp
    ),
    spec!(
        "containers.compose_down",
        "Bajar el Compose del proyecto…",
        [],
        ComposeDown
    ),
    spec!("ports.focus", "Puertos", ["ctrl-alt-shift-p"], FocusPorts),
    spec!("ports.refresh", "Refrescar los puertos", [], RefreshPorts),
    spec!(
        "ports.toggle_all",
        "Puertos: ver todos o solo los del proyecto",
        [],
        ToggleAllPorts
    ),
    spec!("git.focus", "Git", ["ctrl-alt-shift-g"], FocusGit),
    spec!("git.refresh", "Git: refrescar", [], RefreshGit),
    spec!(
        "git.stage_all",
        "Git: preparar todos los cambios",
        [],
        GitStageAll
    ),
    spec!("git.commit", "Git: confirmar (commit)…", [], GitCommit),
    spec!(
        "git.open_diff",
        "Git: ver el diff del archivo seleccionado",
        [],
        GitOpenDiff
    ),
    spec!("git.push", "Git: push", [], GitPush),
    spec!("git.pull", "Git: pull", [], GitPull),
    spec!("git.fetch", "Git: fetch", [], GitFetch),
    spec!(
        "git.sync",
        "Git: sincronizar con el remoto (pull + push)",
        [],
        GitSync
    ),
    spec!(
        "git.switch_branch",
        "Git: cambiar de rama…",
        [],
        GitSwitchBranch
    ),
    spec!("git.create_branch", "Git: crear rama…", [], GitCreateBranch),
    spec!(
        "git.toggle_tree_view",
        "Git: ver archivos en árbol o en lista",
        [],
        GitToggleTreeView
    ),
    spec!(
        "git.focus_graph",
        "Git: ir al grafo de commits",
        [],
        GitFocusGraph
    ),
    spec!(
        "git.graph_scope",
        "Git: grafo de todas las ramas o automático",
        [],
        GitToggleGraphScope
    ),
    spec!(
        "sidebar.show_all",
        "Ver todas las terminales",
        ["alt-1"],
        ShowAll
    ),
    spec!(
        "sidebar.show_agents",
        "Ver solo agentes",
        ["alt-2"],
        ShowAgents
    ),
    spec!(
        "sidebar.show_shells",
        "Ver solo shells",
        ["alt-3"],
        ShowShells
    ),
    spec!(
        "project.add",
        "Añadir proyecto…",
        ["ctrl-shift-o"],
        AddProject
    ),
    spec!(
        "project.add_wsl",
        "Añadir proyecto WSL…",
        ["ctrl-alt-shift-o"],
        AddWslProject,
        true
    ),
    spec!("project.add_ssh", "Añadir proyecto SSH…", [], AddSshProject),
    spec!(
        "project.next",
        "Proyecto siguiente",
        ["ctrl-alt-pagedown"],
        NextProject
    ),
    spec!(
        "project.previous",
        "Proyecto anterior",
        ["ctrl-alt-pageup"],
        PreviousProject
    ),
    spec!("ssh.new_profile", "Nuevo perfil SSH…", [], NewSshProfile),
    spec!(
        "palette.open",
        "Paleta de comandos",
        ["ctrl-shift-p", "ctrl-shift-k"],
        OpenPalette
    ),
    spec!(
        "terminal.select_link",
        "Abrir o copiar un enlace de la terminal",
        ["ctrl-shift-l"],
        axf_term_view::SelectLink
    ),
    spec!(
        "terminal.find",
        "Buscar en la terminal",
        ["ctrl-shift-f"],
        axf_term_view::FindInTerminal
    ),
    spec!("theme.next", "Siguiente tema", [], NextTheme),
    spec!("settings.open", "Ajustes", ["ctrl-,"], OpenSettings),
    spec!("config.open", "Abrir config.toml", [], OpenConfig),
    spec!("app.quit", "Salir", ["ctrl-shift-q"], Quit),
];

/// Acción de la paleta/keymap que lanza cada agente integrado:
/// `(id del agente, id de la acción)`.
pub(crate) const AGENT_LAUNCH_ACTIONS: &[(&str, &str)] = &[
    ("opencode", "agents.open_opencode"),
    ("copilot", "agents.open_copilot"),
    ("claude-code", "agents.open_claude_code"),
    ("agy", "agents.open_agy"),
    ("codex", "agents.open_codex"),
];

/// Acción que lanza el agente `agent`, si tiene una propia.
pub(crate) fn agent_launch_action(agent: &str) -> Option<&'static ActionSpec> {
    AGENT_LAUNCH_ACTIONS
        .iter()
        .find(|(id, _)| *id == agent)
        .and_then(|(_, action)| find(action))
}

/// Icono de cada acción en la paleta: id exacto o prefijo terminado en `.`.
/// Gana la primera entrada que encaja, así que los ids exactos van antes que
/// sus prefijos.
const ACTION_ICONS: &[(&str, &str)] = &[
    ("tab.new", icons::PLUS),
    ("tab.close", icons::CLOSE),
    ("tab.next", icons::CHEVRON_RIGHT),
    ("tab.previous", icons::CHEVRON_LEFT),
    ("tab.restart", icons::RESTART),
    ("tab.rename", icons::RENAME),
    ("tab.reset_title", icons::RENAME),
    ("tab.move_next_pane", icons::COLUMNS),
    ("pane.split_right", icons::SPLIT_HORIZONTAL),
    ("pane.split_down", icons::SPLIT_VERTICAL),
    ("pane.close", icons::CLOSE),
    ("pane.", icons::COLUMNS),
    ("agents.", icons::BELL),
    ("sidebar.show_", icons::FILTER),
    ("sidebar.", icons::SIDEBAR),
    ("statusbar.", icons::MENU),
    ("dock.move_panel_up", icons::CHEVRON_UP),
    ("dock.move_panel_down", icons::CHEVRON_DOWN),
    ("dock.", icons::DOCK_EXPAND),
    ("notifications.", icons::BELL),
    ("explorer.", icons::FILE_TREE),
    ("containers.compose_", icons::STACK),
    ("containers.", icons::CONTAINER),
    ("ports.", icons::PLUG_CONNECTED),
    ("git.commit", icons::GIT_COMMIT),
    ("git.sync", icons::GIT_SYNC),
    ("git.create_branch", icons::GIT_BRANCH_PLUS),
    ("git.toggle_tree_view", icons::FILE_TREE),
    ("git.focus_graph", icons::GIT_COMMIT),
    ("git.graph_scope", icons::STACK),
    ("git.open_diff", icons::FILE_DIFF),
    ("git.push", icons::ARROW_BAR_UP),
    ("git.pull", icons::ARROW_BAR_DOWN),
    ("git.", icons::GIT_BRANCH),
    ("project.add_wsl", icons::BRAND_LINUX),
    ("project.add_ssh", icons::SERVER),
    ("project.next", icons::CHEVRON_DOWN),
    ("project.previous", icons::CHEVRON_UP),
    ("ssh.", icons::SERVER),
    ("project.", icons::FOLDER_PLUS),
    ("palette.", icons::SEARCH),
    ("terminal.select_link", icons::EXTERNAL_LINK),
    ("terminal.find", icons::SEARCH),
    ("theme.", icons::PALETTE),
    ("settings.", icons::SETTINGS),
    ("config.", icons::FILE_COG),
    ("app.quit", icons::CLOSE),
];

/// Entrada de [`ACTION_ICONS`] que encaja con `id`.
fn icon_entry(id: &str) -> Option<&'static str> {
    ACTION_ICONS
        .iter()
        .find(|(key, _)| {
            if key.ends_with('.') || key.ends_with('_') {
                id.starts_with(key)
            } else {
                id == *key
            }
        })
        .map(|(_, icon)| *icon)
}

/// Icono de la acción `id` (genérico si no hay entrada).
pub(crate) fn icon(id: &str) -> &'static str {
    icon_entry(id).unwrap_or(icons::CHEVRON_RIGHT)
}

/// Fila de menú de la acción `id`: su etiqueta, icono y atajo vigente; al
/// elegirla se despacha la acción.
pub(crate) fn menu_entry(id: &str, cx: &axf_ui::gpui::App) -> axf_ui::components::MenuEntry {
    let entry = axf_ui::components::MenuEntry::new(find(id).map_or(id, |spec| spec.label))
        .icon(icon(id))
        .keys_opt(crate::titlebar::shortcut(id, cx));
    match find(id) {
        Some(spec) => entry.action((spec.build)()),
        None => entry,
    }
}

/// Busca una acción por id.
pub(crate) fn find(id: &str) -> Option<&'static ActionSpec> {
    REGISTRY.iter().find(|spec| spec.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique() {
        let mut seen = HashSet::new();
        for spec in REGISTRY {
            assert!(seen.insert(spec.id), "id repetido: {}", spec.id);
        }
    }

    #[test]
    fn default_keys_are_unique() {
        let mut seen = HashSet::new();
        for spec in REGISTRY {
            for key in spec.keys {
                assert!(seen.insert(*key), "atajo repetido: {key}");
            }
        }
    }

    #[test]
    fn find_returns_registered_action() {
        assert_eq!(
            find("tab.new").map(|spec| spec.label),
            Some("Nueva terminal")
        );
        assert!(find("nope").is_none());
    }

    #[test]
    fn every_action_has_a_specific_icon() {
        for spec in REGISTRY {
            assert!(icon_entry(spec.id).is_some(), "{} sin icono", spec.id);
        }
        assert_eq!(icon("tab.next"), icons::CHEVRON_RIGHT);
        assert_eq!(icon("pane.focus_left"), icons::COLUMNS);
        assert_eq!(icon("pane.close"), icons::CLOSE);
        assert_eq!(icon("containers.compose_up"), icons::STACK);
    }

    #[test]
    fn agent_launch_actions_match_builtin_agents() {
        let registry = axf_agents::AgentRegistry::default();
        for (agent, action) in AGENT_LAUNCH_ACTIONS {
            assert!(find(action).is_some(), "falta la acción {action}");
            assert!(
                registry.get(&axf_agents::AgentKind::new(agent)).is_some(),
                "agente desconocido: {agent}"
            );
        }
    }
}
