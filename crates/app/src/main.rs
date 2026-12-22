//! Axfterm: terminal workspace nativo y keyboard-first.
//!
//! Arranque: rutas → logs → config (descubre perfiles la primera vez) →
//! sesión → temas → ventana. Todo lo que toca disco ocurre aquí antes de
//! abrir la ventana, o en tareas de fondo después.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod appearance;
mod askpass_dialog;
mod close_dialog;
mod containers;
mod dialog_frame;
mod explorer;
mod folder_browser;
mod fuzzy;
mod git;
mod history;
mod icon_ids;
mod keymap;
mod launcher;
mod logging;
mod model;
mod notifications;
mod palette;
mod panes;
mod ports;
mod posix;
mod rename_dialog;
mod right_dock;
mod settings;
mod sidebar;
mod spawn_plan;
mod ssh_dialog;
mod ssh_wizard;
mod statusbar;
#[cfg(feature = "studio")]
mod studio;
mod tab_info;
mod tab_sheet;
mod titlebar;
mod toasts;
mod window_state;
mod workspace_view;
mod wsl_dialog;

use std::path::PathBuf;

use axf_config::ConfigPaths;
use axf_term_view::{SendBacktab, SendTab, TERMINAL_CONTEXT};
use axf_ui::Assets;
use axf_ui::gpui::{
    App, AppContext as _, KeyBinding, TitlebarOptions, WindowOptions, point, px, size,
};

use actions::{
    ASKPASS_CONTEXT, CONFIRM_CLOSE_CONTEXT, CONTAINERS_CONTEXT, EXPLORER_CONTEXT,
    FOLDER_BROWSER_CONTEXT, GIT_BRANCHES_CONTEXT, GIT_COMMIT_CONTEXT, GIT_COMMIT_INPUT_CONTEXT,
    GIT_CONTEXT, GIT_GRAPH_CONTEXT, LAUNCHER_CONTEXT, NOTIFICATIONS_CONTEXT, PALETTE_CONTEXT,
    PORTS_CONTEXT, RENAME_CONTEXT, SETTINGS_CONTEXT, SIDEBAR_CONTEXT, SSH_CONTEXT,
    SSH_WIZARD_CONTEXT, WELCOME_CONTEXT, WSL_CONTEXT, commit as commit_nav,
    containers as containers_nav, explorer as explorer_nav, git as git_nav,
    notifications as notifications_nav, palette as palette_nav, ports as ports_nav,
    settings as settings_nav, sidebar as nav, ssh_wizard as ssh_wizard_nav, welcome as welcome_nav,
    wsl as wsl_nav,
};
use keymap::{ActiveKeymap, Keymap};
use model::{AppModel, Startup};
use workspace_view::WorkspaceView;

/// Atajos internos (no configurables): navegación de paleta, sidebar y
/// diálogos, Tab/Shift+Tab para la terminal y las teclas de su barra de
/// búsqueda.
pub(crate) fn internal_bindings() -> Vec<KeyBinding> {
    let mut bindings = vec![
        KeyBinding::new("tab", SendTab, Some(TERMINAL_CONTEXT)),
        KeyBinding::new("shift-tab", SendBacktab, Some(TERMINAL_CONTEXT)),
        KeyBinding::new("down", palette_nav::Next, Some(PALETTE_CONTEXT)),
        KeyBinding::new("up", palette_nav::Previous, Some(PALETTE_CONTEXT)),
        KeyBinding::new("ctrl-n", palette_nav::Next, Some(PALETTE_CONTEXT)),
        KeyBinding::new("ctrl-p", palette_nav::Previous, Some(PALETTE_CONTEXT)),
        KeyBinding::new("tab", palette_nav::NextScope, Some(PALETTE_CONTEXT)),
        KeyBinding::new(
            "shift-tab",
            palette_nav::PreviousScope,
            Some(PALETTE_CONTEXT),
        ),
        KeyBinding::new("escape", palette_nav::Cancel, Some(PALETTE_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(WSL_CONTEXT)),
        KeyBinding::new("alt-right", wsl_nav::NextDistro, Some(WSL_CONTEXT)),
        KeyBinding::new("alt-left", wsl_nav::PreviousDistro, Some(WSL_CONTEXT)),
        KeyBinding::new("down", palette_nav::Next, Some(GIT_BRANCHES_CONTEXT)),
        KeyBinding::new("up", palette_nav::Previous, Some(GIT_BRANCHES_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(GIT_BRANCHES_CONTEXT)),
        KeyBinding::new("down", palette_nav::Next, Some(LAUNCHER_CONTEXT)),
        KeyBinding::new("up", palette_nav::Previous, Some(LAUNCHER_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(LAUNCHER_CONTEXT)),
        KeyBinding::new("up", welcome_nav::Up, Some(WELCOME_CONTEXT)),
        KeyBinding::new("down", welcome_nav::Down, Some(WELCOME_CONTEXT)),
        KeyBinding::new("left", welcome_nav::Left, Some(WELCOME_CONTEXT)),
        KeyBinding::new("right", welcome_nav::Right, Some(WELCOME_CONTEXT)),
        KeyBinding::new("home", welcome_nav::First, Some(WELCOME_CONTEXT)),
        KeyBinding::new("enter", welcome_nav::Activate, Some(WELCOME_CONTEXT)),
        KeyBinding::new("down", commit_nav::Next, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("up", commit_nav::Previous, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("enter", commit_nav::Advance, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("escape", commit_nav::Back, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("ctrl-enter", commit_nav::Confirm, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("left", commit_nav::Left, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("right", commit_nav::Right, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new("alt-right", commit_nav::NextIcon, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new(
            "alt-left",
            commit_nav::PreviousIcon,
            Some(GIT_COMMIT_CONTEXT),
        ),
        KeyBinding::new("tab", commit_nav::FocusNext, Some(GIT_COMMIT_CONTEXT)),
        KeyBinding::new(
            "shift-tab",
            commit_nav::FocusPrevious,
            Some(GIT_COMMIT_CONTEXT),
        ),
        KeyBinding::new(
            "ctrl-enter",
            commit_nav::Confirm,
            Some(GIT_COMMIT_INPUT_CONTEXT),
        ),
        KeyBinding::new("tab", commit_nav::FocusNext, Some(GIT_COMMIT_INPUT_CONTEXT)),
        KeyBinding::new(
            "shift-tab",
            commit_nav::FocusPrevious,
            Some(GIT_COMMIT_INPUT_CONTEXT),
        ),
        KeyBinding::new("down", ssh_wizard_nav::Next, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new("up", ssh_wizard_nav::Previous, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new("tab", ssh_wizard_nav::FocusNext, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new(
            "shift-tab",
            ssh_wizard_nav::FocusPrevious,
            Some(SSH_WIZARD_CONTEXT),
        ),
        KeyBinding::new("tab", ssh_wizard_nav::FocusNext, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new(
            "shift-tab",
            ssh_wizard_nav::FocusPrevious,
            Some(SSH_WIZARD_CONTEXT),
        ),
        KeyBinding::new("enter", ssh_wizard_nav::Advance, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new("escape", ssh_wizard_nav::Back, Some(SSH_WIZARD_CONTEXT)),
        KeyBinding::new(
            "ctrl-enter",
            ssh_wizard_nav::Confirm,
            Some(SSH_WIZARD_CONTEXT),
        ),
        KeyBinding::new("escape", palette_nav::Cancel, Some(RENAME_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(SSH_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(ASKPASS_CONTEXT)),
        KeyBinding::new("enter", palette_nav::Accept, Some(ASKPASS_CONTEXT)),
        KeyBinding::new("down", wsl_nav::Next, Some(SSH_CONTEXT)),
        KeyBinding::new("up", wsl_nav::Previous, Some(SSH_CONTEXT)),
        KeyBinding::new("ctrl-n", wsl_nav::Next, Some(SSH_CONTEXT)),
        KeyBinding::new("ctrl-p", wsl_nav::Previous, Some(SSH_CONTEXT)),
        KeyBinding::new("enter", palette_nav::Accept, Some(SSH_CONTEXT)),
        KeyBinding::new("escape", palette_nav::Cancel, Some(CONFIRM_CLOSE_CONTEXT)),
        KeyBinding::new(
            "escape",
            notifications_nav::Cancel,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new("down", notifications_nav::Next, Some(NOTIFICATIONS_CONTEXT)),
        KeyBinding::new(
            "up",
            notifications_nav::Previous,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new(
            "enter",
            notifications_nav::Activate,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new(
            "delete",
            notifications_nav::Dismiss,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new(
            "backspace",
            notifications_nav::Dismiss,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new(
            "right",
            notifications_nav::NextFilter,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new(
            "left",
            notifications_nav::PreviousFilter,
            Some(NOTIFICATIONS_CONTEXT),
        ),
        KeyBinding::new("enter", palette_nav::Accept, Some(CONFIRM_CLOSE_CONTEXT)),
        KeyBinding::new("down", wsl_nav::Next, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("up", wsl_nav::Previous, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("ctrl-n", wsl_nav::Next, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("ctrl-p", wsl_nav::Previous, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("tab", wsl_nav::Descend, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("alt-up", wsl_nav::Ascend, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("shift-tab", wsl_nav::Ascend, Some(FOLDER_BROWSER_CONTEXT)),
        KeyBinding::new("escape", settings_nav::Cancel, Some(SETTINGS_CONTEXT)),
        KeyBinding::new("ctrl-s", settings_nav::Save, Some(SETTINGS_CONTEXT)),
        KeyBinding::new("ctrl-f", settings_nav::Search, Some(SETTINGS_CONTEXT)),
        KeyBinding::new(
            "ctrl-tab",
            settings_nav::NextSection,
            Some(SETTINGS_CONTEXT),
        ),
        KeyBinding::new(
            "ctrl-shift-tab",
            settings_nav::PreviousSection,
            Some(SETTINGS_CONTEXT),
        ),
        KeyBinding::new("down", nav::Next, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("up", nav::Previous, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("enter", nav::Activate, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("space", nav::Activate, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("left", nav::Collapse, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("right", nav::Expand, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("escape", nav::Escape, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("alt-up", nav::MoveUp, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("alt-down", nav::MoveDown, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("t", nav::NewTerminal, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("a", nav::Launch, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("i", nav::Peek, Some(SIDEBAR_CONTEXT)),
        KeyBinding::new("down", explorer_nav::Next, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("up", explorer_nav::Previous, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("home", explorer_nav::First, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("end", explorer_nav::Last, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("enter", explorer_nav::Activate, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("space", explorer_nav::Activate, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("left", explorer_nav::Collapse, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("right", explorer_nav::Expand, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("shift-f10", explorer_nav::OpenMenu, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("menu", explorer_nav::OpenMenu, Some(EXPLORER_CONTEXT)),
        KeyBinding::new(
            "ctrl-enter",
            explorer_nav::InsertPath,
            Some(EXPLORER_CONTEXT),
        ),
        KeyBinding::new("ctrl-c", explorer_nav::CopyPath, Some(EXPLORER_CONTEXT)),
        KeyBinding::new(
            "ctrl-shift-c",
            explorer_nav::CopyRelativePath,
            Some(EXPLORER_CONTEXT),
        ),
        KeyBinding::new("escape", explorer_nav::Escape, Some(EXPLORER_CONTEXT)),
        KeyBinding::new("down", containers_nav::Next, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("up", containers_nav::Previous, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("home", containers_nav::First, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("end", containers_nav::Last, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("enter", containers_nav::Activate, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("left", containers_nav::Collapse, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("right", containers_nav::Expand, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new(
            "shift-f10",
            containers_nav::OpenMenu,
            Some(CONTAINERS_CONTEXT),
        ),
        KeyBinding::new("menu", containers_nav::OpenMenu, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new(
            "ctrl-enter",
            containers_nav::Shell,
            Some(CONTAINERS_CONTEXT),
        ),
        KeyBinding::new("space", containers_nav::StartStop, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("ctrl-r", containers_nav::Restart, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("delete", containers_nav::Remove, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("ctrl-c", containers_nav::CopyId, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("ctrl-o", containers_nav::OpenPort, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("escape", containers_nav::Escape, Some(CONTAINERS_CONTEXT)),
        KeyBinding::new("down", git_nav::Next, Some(GIT_CONTEXT)),
        KeyBinding::new("up", git_nav::Previous, Some(GIT_CONTEXT)),
        KeyBinding::new("home", git_nav::First, Some(GIT_CONTEXT)),
        KeyBinding::new("end", git_nav::Last, Some(GIT_CONTEXT)),
        KeyBinding::new("enter", git_nav::Activate, Some(GIT_CONTEXT)),
        KeyBinding::new("left", git_nav::Collapse, Some(GIT_CONTEXT)),
        KeyBinding::new("right", git_nav::Expand, Some(GIT_CONTEXT)),
        KeyBinding::new("shift-f10", git_nav::OpenMenu, Some(GIT_CONTEXT)),
        KeyBinding::new("menu", git_nav::OpenMenu, Some(GIT_CONTEXT)),
        KeyBinding::new("space", git_nav::ToggleStage, Some(GIT_CONTEXT)),
        KeyBinding::new("delete", git_nav::Discard, Some(GIT_CONTEXT)),
        KeyBinding::new("ctrl-o", git_nav::OpenFile, Some(GIT_CONTEXT)),
        KeyBinding::new("escape", git_nav::Escape, Some(GIT_CONTEXT)),
        KeyBinding::new("down", git_nav::Next, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("up", git_nav::Previous, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("home", git_nav::First, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("end", git_nav::Last, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("enter", git_nav::Activate, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("left", git_nav::Collapse, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("right", git_nav::Expand, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("shift-f10", git_nav::OpenMenu, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("menu", git_nav::OpenMenu, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("ctrl-o", git_nav::OpenFile, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("escape", git_nav::Escape, Some(GIT_GRAPH_CONTEXT)),
        KeyBinding::new("down", ports_nav::Next, Some(PORTS_CONTEXT)),
        KeyBinding::new("up", ports_nav::Previous, Some(PORTS_CONTEXT)),
        KeyBinding::new("home", ports_nav::First, Some(PORTS_CONTEXT)),
        KeyBinding::new("end", ports_nav::Last, Some(PORTS_CONTEXT)),
        KeyBinding::new("enter", ports_nav::Activate, Some(PORTS_CONTEXT)),
        KeyBinding::new("left", ports_nav::Collapse, Some(PORTS_CONTEXT)),
        KeyBinding::new("right", ports_nav::Expand, Some(PORTS_CONTEXT)),
        KeyBinding::new("shift-f10", ports_nav::OpenMenu, Some(PORTS_CONTEXT)),
        KeyBinding::new("menu", ports_nav::OpenMenu, Some(PORTS_CONTEXT)),
        KeyBinding::new("delete", ports_nav::Kill, Some(PORTS_CONTEXT)),
        KeyBinding::new("ctrl-c", ports_nav::CopyUrl, Some(PORTS_CONTEXT)),
        KeyBinding::new("ctrl-t", ports_nav::GoToTerminal, Some(PORTS_CONTEXT)),
        KeyBinding::new("escape", ports_nav::Escape, Some(PORTS_CONTEXT)),
    ];
    bindings.extend(axf_term_view::find_bindings());
    bindings
}

/// Lee todo lo necesario antes de abrir la ventana.
fn load_startup(paths: ConfigPaths) -> Startup {
    let mut warnings = Vec::new();
    if let Err(error) = paths.ensure() {
        warnings.push(error.to_string());
    }
    let loaded = axf_config::load_or_create(&paths.config);
    warnings.extend(loaded.warning);
    let config_text = axf_config::read_config_text(&paths.config).unwrap_or_default();
    let session = axf_workspace::load_or_recover(&paths.session);
    warnings.extend(session.warning);
    // Sin pestañas restauradas se estrena epoch: el historial de otra vida
    // no debe aparecer en una pestaña nueva.
    let history = if loaded.config.terminal.restore_history {
        history::HistoryStore::open(paths.history.clone(), session.workspace.tab_count() == 0)
    } else {
        history::HistoryStore::disabled()
    };
    let themes = appearance::catalog(axf_ui::theme::load_dir(&paths.themes));
    warnings.extend(
        themes
            .errors
            .iter()
            .map(|error| format!("Tema inválido: {error}")),
    );
    Startup {
        config: loaded.config,
        config_text,
        paths,
        themes,
        workspace: session.workspace,
        save_session: !session.preserve_file,
        warnings,
        history,
        open_folders: Vec::new(),
    }
}

#[expect(
    clippy::print_stderr,
    reason = "fallo fatal de arranque, antes de que exista una ventana"
)]
fn main() {
    // `ssh` nos lanza como askpass de una pestaña: reenviar el prompt a la
    // ventana y salir, sin logging ni GPUI.
    let raw_args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if axf_askpass::is_askpass_invocation(&raw_args) {
        std::process::exit(axf_askpass::client::run(&raw_args));
    }
    let paths = match ConfigPaths::resolve() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("axfterm: no se encontró el directorio de configuración: {error}");
            std::process::exit(1);
        }
    };
    logging::init(&paths.logs);
    #[cfg_attr(
        not(feature = "studio"),
        expect(unused_mut, reason = "Studio quita sus argumentos")
    )]
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    #[cfg(feature = "studio")]
    let studio = studio::parse_args(&mut args);
    let folders: Vec<PathBuf> = args
        .into_iter()
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .collect();
    let mut startup = load_startup(paths);
    startup.open_folders = folders;
    #[cfg(feature = "studio")]
    let studio = match studio.map(|launch| studio::prepare(&mut startup).map(|seed| (launch, seed)))
    {
        Some(Ok(studio)) => Some(studio),
        Some(Err(error)) => {
            eprintln!("axfterm studio: {error}");
            std::process::exit(1);
        }
        None => None,
    };

    axf_ui::gpui::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            axf_ui::init(cx);
            startup
                .warnings
                .extend(appearance::apply(cx, &startup.config, &startup.themes));
            let keymap = Keymap::resolve(&startup.config.keymap);
            keymap.install(cx);
            startup.warnings.extend(keymap.errors.iter().cloned());
            cx.set_global(ActiveKeymap(keymap));

            // Studio abre siempre a tamaño fijo para capturas reproducibles.
            #[cfg(feature = "studio")]
            let (window_size, saved_window) = if studio.is_some() {
                (size(px(1440.0), px(900.0)), None)
            } else {
                (size(px(1280.0), px(800.0)), startup.workspace.window())
            };
            #[cfg(not(feature = "studio"))]
            let (window_size, saved_window) =
                (size(px(1280.0), px(800.0)), startup.workspace.window());
            let (window_bounds, display_id) =
                window_state::initial_bounds(saved_window, window_size, cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                display_id,
                titlebar: Some(TitlebarOptions {
                    title: Some("Axfterm".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(9.0), px(9.0))),
                }),
                app_owns_titlebar_drag: true,
                window_min_size: Some(window_state::min_size()),
                ..Default::default()
            };
            let opened = axf_ui::gpui::open_window(options, cx, move |window, cx| {
                let model = cx.new(|cx| AppModel::new(startup, cx));
                let closing = model.clone();
                // Guardar historial y sesión es asíncrono: la ventana no se
                // cierra aquí, la app sale cuando termina `request_quit`.
                window.on_window_should_close(cx, move |window, cx| {
                    let state = window_state::capture(window, cx);
                    closing.update(cx, |model, cx| model.request_quit(state, cx));
                    false
                });
                cx.new(|cx| WorkspaceView::new(model, window, cx))
            });
            match opened {
                Err(error) => {
                    tracing::error!("no se pudo abrir la ventana: {error}");
                    cx.quit();
                }
                #[cfg(feature = "studio")]
                Ok((handle, view)) => {
                    if let Some((launch, seed)) = studio {
                        view.update(cx, |view, cx| view.studio_seed(seed, cx));
                        cx.spawn(async move |cx| studio::run(launch, handle, view, cx).await)
                            .detach();
                    }
                }
                #[cfg(not(feature = "studio"))]
                Ok(_) => {}
            }
        });
}
