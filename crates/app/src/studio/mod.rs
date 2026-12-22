//! Axfterm Studio: demo fija y capturas PNG para revisar la UI.
//!
//! Solo se compila con la feature `studio` y nunca entra en release. El
//! lanzador (`scripts/studio.ps1`) apunta `AXFTERM_CONFIG_DIR` a un directorio
//! propio, así que jamás toca la config ni la sesión del usuario.
//!
//! Flujo: `--studio-shots <dir>` sustituye la sesión por la demo, abre la
//! ventana a 1440×900, recorre las escenas de [`SCENES`], guarda un PNG por
//! escena y sale.

pub(crate) mod fixture;

use std::path::PathBuf;
use std::time::Duration;

use axf_ui::gpui::{Action, AnyWindowHandle, App, AsyncApp, Context, Entity, Window};

use crate::actions::{FocusExplorer, OpenPalette};
use crate::containers::StudioContainers;
use crate::git::{StudioGit, StudioStep};
use crate::model::Startup;
use crate::ports::StudioPorts;
use crate::settings::draft::SettingsSection;
use crate::settings::studio::StudioState;
use crate::workspace_view::WorkspaceView;

pub(crate) use fixture::{SSH_CONFIG_HOSTS, Seed, SeededAgent, started_at};

/// Espera antes de cada captura: deja que los PTY pinten y el layout asiente.
const SETTLE: Duration = Duration::from_millis(1_500);
/// Espera tras el arranque: shells y primera salida.
const BOOT: Duration = Duration::from_millis(4_000);

/// Opciones de arranque.
#[derive(Clone, Debug)]
pub(crate) struct Launch {
    /// Directorio de los PNG.
    pub(crate) shots: PathBuf,
    /// Solo estas escenas (vacío = todas).
    pub(crate) only: Vec<String>,
}

/// Una escena: preparación + nombre del PNG.
#[derive(Clone, Copy, Debug)]
enum Scene {
    /// Workspace de la demo con un tema.
    Theme(&'static str),
    /// One Dark con otro tamaño base de fuente.
    Font(f32),
    /// Paleta abierta.
    Palette,
    /// Paleta abierta con la selección en el último elemento: comprueba que
    /// se listan todas las secciones y que la lista sigue a la selección.
    PaletteEnd,
    /// One Dark tras despachar una acción (secciones del panel derecho).
    Action(fn() -> Box<dyn Action>),
    /// Panel de ajustes abierto en una sección.
    Settings(SettingsSection),
    /// Panel de ajustes con otro tema y tamaño base de fuente.
    SettingsLook(&'static str, f32, SettingsSection),
    /// Panel de ajustes en un estado concreto.
    SettingsState(StudioState),
    /// Workspace vacío: pantalla de bienvenida con un tema y un tamaño base de fuente
    /// (uno grande comprueba que el contenido hace scroll y no se corta).
    Welcome(&'static str, f32),
    /// Sección Git con un tema y un tamaño base de fuente.
    Git(&'static str, f32, StudioGit),
    /// Sección Puertos con tema, tamaño base de fuente y ancho del panel.
    Ports(&'static str, f32, Option<u16>, StudioPorts),
    /// Sección Contenedores, igual.
    Containers(&'static str, f32, Option<u16>, StudioContainers),
    /// One Dark tras un gancho de la vista raíz.
    Hook(fn(&mut WorkspaceView, &mut Window, &mut Context<'_, WorkspaceView>)),
}

const SCENES: &[(&str, Scene)] = &[
    ("one-dark", Scene::Theme("One Dark")),
    ("one-light", Scene::Theme("One Light")),
    ("monokai", Scene::Theme("Monokai")),
    ("monokai-light", Scene::Theme("Monokai Light")),
    ("cobalt2", Scene::Theme("Cobalt2")),
    ("cobalt2-light", Scene::Theme("Cobalt2 Light")),
    ("font-12", Scene::Font(12.0)),
    ("font-17", Scene::Font(17.0)),
    ("palette", Scene::Palette),
    ("palette-end", Scene::PaletteEnd),
    (
        "project-other",
        Scene::Hook(WorkspaceView::studio_other_project),
    ),
    (
        "project-empty",
        Scene::Hook(WorkspaceView::studio_empty_project),
    ),
    ("dock-git", Scene::Git("One Dark", 14.0, StudioGit::List)),
    (
        "dock-git-tree",
        Scene::Git("Cobalt2", 14.0, StudioGit::Tree),
    ),
    (
        "dock-git-light",
        Scene::Git("One Light", 14.0, StudioGit::Tree),
    ),
    (
        "dock-git-font-17",
        Scene::Git("One Dark", 17.0, StudioGit::List),
    ),
    (
        "dock-git-branches",
        Scene::Git("One Dark", 14.0, StudioGit::Branches),
    ),
    (
        "dock-git-discard",
        Scene::Git("One Dark", 14.0, StudioGit::Discard),
    ),
    (
        "dock-git-filter",
        Scene::Git("One Dark", 14.0, StudioGit::Filter),
    ),
    (
        "dock-git-card",
        Scene::Git("One Dark", 14.0, StudioGit::Card),
    ),
    (
        "commit-type",
        Scene::Git("One Dark", 14.0, StudioGit::Commit(StudioStep::Type)),
    ),
    (
        "commit-message",
        Scene::Git("One Light", 14.0, StudioGit::Commit(StudioStep::Message)),
    ),
    (
        "commit-error",
        Scene::Git("Cobalt2", 12.0, StudioGit::Commit(StudioStep::MessageError)),
    ),
    (
        "commit-details",
        Scene::Git("One Dark", 17.0, StudioGit::Commit(StudioStep::Details)),
    ),
    (
        "dock-ports",
        Scene::Ports("One Dark", 14.0, None, StudioPorts::Project),
    ),
    (
        "dock-ports-all",
        Scene::Ports("Cobalt2", 14.0, Some(400), StudioPorts::All),
    ),
    (
        "dock-ports-light",
        Scene::Ports("One Light", 14.0, None, StudioPorts::All),
    ),
    (
        "dock-ports-narrow",
        Scene::Ports("One Dark", 12.0, Some(224), StudioPorts::All),
    ),
    (
        "dock-ports-font-17",
        Scene::Ports("One Dark", 17.0, None, StudioPorts::Project),
    ),
    (
        "dock-ports-kill",
        Scene::Ports("One Dark", 14.0, None, StudioPorts::Kill),
    ),
    (
        "dock-ports-filter",
        Scene::Ports("One Dark", 14.0, None, StudioPorts::Filter),
    ),
    (
        "dock-ports-no-matches",
        Scene::Ports("One Dark", 14.0, None, StudioPorts::NoMatches),
    ),
    (
        "dock-ports-loading",
        Scene::Ports("One Dark", 14.0, None, StudioPorts::Loading),
    ),
    (
        "dock-containers",
        Scene::Containers("One Dark", 14.0, None, StudioContainers::Project),
    ),
    (
        "dock-containers-all",
        Scene::Containers("Cobalt2", 14.0, Some(400), StudioContainers::All),
    ),
    (
        "dock-containers-light",
        Scene::Containers("One Light", 14.0, None, StudioContainers::All),
    ),
    (
        "dock-containers-narrow",
        Scene::Containers("One Dark", 12.0, Some(224), StudioContainers::Project),
    ),
    (
        "dock-containers-font-17",
        Scene::Containers("One Dark", 17.0, None, StudioContainers::Project),
    ),
    (
        "dock-containers-running",
        Scene::Containers("One Dark", 14.0, None, StudioContainers::Running),
    ),
    (
        "dock-containers-remove",
        Scene::Containers("One Dark", 14.0, None, StudioContainers::Remove),
    ),
    (
        "dock-containers-filter",
        Scene::Containers("One Dark", 14.0, None, StudioContainers::Filter),
    ),
    (
        "dock-containers-down",
        Scene::Containers("One Dark", 14.0, None, StudioContainers::Down),
    ),
    ("dock-explorer", Scene::Action(|| Box::new(FocusExplorer))),
    (
        "dock-explorer-filter",
        Scene::Hook(WorkspaceView::studio_explorer_filter),
    ),
    (
        "dock-explorer-changes",
        Scene::Hook(WorkspaceView::studio_explorer_changes),
    ),
    ("settings", Scene::Settings(SettingsSection::Appearance)),
    (
        "settings-terminal",
        Scene::Settings(SettingsSection::Terminal),
    ),
    (
        "settings-profiles",
        Scene::Settings(SettingsSection::Profiles),
    ),
    (
        "settings-shortcuts",
        Scene::Settings(SettingsSection::Shortcuts),
    ),
    ("settings-agents", Scene::Settings(SettingsSection::Agents)),
    ("settings-files", Scene::Settings(SettingsSection::Files)),
    (
        "settings-containers",
        Scene::Settings(SettingsSection::Containers),
    ),
    ("settings-ports", Scene::Settings(SettingsSection::Ports)),
    ("settings-git", Scene::Settings(SettingsSection::Git)),
    (
        "settings-changes",
        Scene::SettingsState(StudioState::Changes),
    ),
    (
        "settings-font-picker",
        Scene::SettingsState(StudioState::FontPicker),
    ),
    (
        "settings-light",
        Scene::SettingsLook("One Light", 14.0, SettingsSection::Terminal),
    ),
    (
        "settings-font-12",
        Scene::SettingsLook("One Dark", 12.0, SettingsSection::Appearance),
    ),
    (
        "settings-font-17",
        Scene::SettingsLook("Cobalt2", 17.0, SettingsSection::Shortcuts),
    ),
    (
        "settings-font-17-look",
        Scene::SettingsLook("Cobalt2", 17.0, SettingsSection::Appearance),
    ),
    ("settings-search", Scene::SettingsState(StudioState::Search)),
    (
        "settings-search-empty",
        Scene::SettingsState(StudioState::SearchEmpty),
    ),
    (
        "settings-profile-editor",
        Scene::SettingsState(StudioState::ProfileEditor),
    ),
    (
        "settings-rule-editor",
        Scene::SettingsState(StudioState::RuleEditor),
    ),
    (
        "settings-shortcut-clash",
        Scene::SettingsState(StudioState::ShortcutClash),
    ),
    (
        "settings-confirm",
        Scene::SettingsState(StudioState::Confirm),
    ),
    ("settings-reveal", Scene::SettingsState(StudioState::Reveal)),
    // Antes que `welcome`, que cierra las pestañas.
    (
        "welcome-pane",
        Scene::Hook(WorkspaceView::studio_empty_pane),
    ),
    ("welcome", Scene::Welcome("One Dark", 14.0)),
    // Sobre la anterior: abajo, izquierda y abajo desde la acción principal.
    (
        "welcome-keys",
        Scene::Hook(WorkspaceView::studio_welcome_keys),
    ),
    // Inicio y Enter: abre la terminal por defecto con el teclado en ella.
    (
        "welcome-open",
        Scene::Hook(WorkspaceView::studio_welcome_open),
    ),
    ("welcome-light", Scene::Welcome("One Light", 14.0)),
    ("welcome-font-17", Scene::Welcome("Cobalt2", 17.0)),
    ("welcome-font-20", Scene::Welcome("One Dark", 20.0)),
    (
        "sidebar-collapsed",
        Scene::Hook(WorkspaceView::studio_collapse_sidebar),
    ),
    ("dock-closed", Scene::Hook(WorkspaceView::studio_close_dock)),
    (
        "sidebar-peek",
        Scene::Hook(WorkspaceView::studio_sidebar_peek),
    ),
    ("link-hints", Scene::Hook(WorkspaceView::studio_link_hints)),
    ("find", Scene::Hook(WorkspaceView::studio_find)),
    ("wsl-dialog", Scene::Hook(WorkspaceView::studio_wsl_dialog)),
    ("ssh-dialog", Scene::Hook(WorkspaceView::studio_ssh_dialog)),
    (
        "ssh-dialog-folders",
        Scene::Hook(WorkspaceView::studio_ssh_dialog_folders),
    ),
    (
        "ssh-wizard-origin",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_origin),
    ),
    (
        "ssh-wizard-connection",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_connection),
    ),
    (
        "ssh-wizard-font-12",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_font_12),
    ),
    (
        "ssh-wizard-font-17",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_font_17),
    ),
    (
        "ssh-wizard-key",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_key),
    ),
    (
        "ssh-wizard-summary",
        Scene::Hook(WorkspaceView::studio_ssh_wizard_summary),
    ),
    (
        "askpass-password",
        Scene::Hook(WorkspaceView::studio_askpass_password),
    ),
    (
        "askpass-passphrase",
        Scene::Hook(WorkspaceView::studio_askpass_passphrase),
    ),
    (
        "askpass-host-key",
        Scene::Hook(WorkspaceView::studio_askpass_host_key),
    ),
    (
        "notifications",
        Scene::Hook(WorkspaceView::studio_notifications),
    ),
    ("toasts", Scene::Hook(WorkspaceView::studio_toasts)),
    (
        "toasts-expanded",
        Scene::Hook(WorkspaceView::studio_toasts_expanded),
    ),
    // Cambian la fuente del terminal: siempre al final.
    ("ligatures", Scene::Hook(WorkspaceView::studio_ligatures)),
    (
        "ligatures-off",
        Scene::Hook(WorkspaceView::studio_ligatures_off),
    ),
    // Quita los proyectos: la última.
    (
        "welcome-first",
        Scene::Hook(WorkspaceView::studio_no_projects),
    ),
];

/// Interpreta `--studio-shots <dir>` y `--studio-only a,b`; los quita de
/// `args`. Devuelve `None` si Studio no se pidió.
pub(crate) fn parse_args(args: &mut Vec<std::ffi::OsString>) -> Option<Launch> {
    let mut launch: Option<Launch> = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].to_string_lossy().to_string();
        let value = || args.get(index + 1).map(|v| v.to_string_lossy().to_string());
        match flag.as_str() {
            "--studio-shots" => {
                let dir = value().map(PathBuf::from).unwrap_or_else(default_dir);
                launch.get_or_insert_with(empty_launch).shots = dir;
                args.drain(index..(index + 2).min(args.len()));
            }
            "--studio-only" => {
                let only = value().unwrap_or_default();
                launch.get_or_insert_with(empty_launch).only = only
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect();
                args.drain(index..(index + 2).min(args.len()));
            }
            _ => index += 1,
        }
    }
    launch
}

fn default_dir() -> PathBuf {
    PathBuf::from("target").join("studio").join("shots")
}

fn empty_launch() -> Launch {
    Launch {
        shots: default_dir(),
        only: Vec::new(),
    }
}

/// Sustituye la sesión cargada por la demo y desactiva su guardado.
///
/// Devuelve lo que hay que sembrar en el modelo cuando exista.
pub(crate) fn prepare(startup: &mut Startup) -> anyhow::Result<Seed> {
    let home = startup
        .paths
        .config
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let demo = fixture::demo(&home, &startup.config)?;
    startup.workspace = demo.workspace;
    startup.save_session = false;
    startup.open_folders.clear();
    // Perfiles SSH de muestra: no se enseñan los de quien captura.
    let binary = startup.config.ssh.binary.clone();
    startup.config.profiles.retain(|profile| !profile.is_ssh());
    for profile in fixture::ssh_profiles(&binary) {
        startup.config.upsert_profile(profile);
    }
    // Sin parpadeo: cada captura debe mostrar el cursor.
    startup.config.terminal.cursor_blink = false;
    Ok(demo.seed)
}

/// Recorre las escenas, captura cada una y cierra la app.
pub(crate) async fn run(
    launch: Launch,
    handle: AnyWindowHandle,
    view: Entity<WorkspaceView>,
    cx: &mut AsyncApp,
) {
    let window = Target { handle, view };
    timer(cx, BOOT).await;
    let _ = window.update(cx, |view, window, cx| {
        view.studio_type_in_shells(window, cx)
    });
    timer(cx, SETTLE).await;
    for (name, scene) in SCENES {
        if !launch.only.is_empty() && !launch.only.iter().any(|only| only == name) {
            continue;
        }
        let prepared = window.update(cx, |view, window, cx| {
            view.studio_reset(window, cx);
            match scene {
                Scene::Theme(theme) => view.studio_appearance(theme, 14.0, cx),
                Scene::Font(size) => view.studio_appearance("One Dark", *size, cx),
                Scene::Palette => {
                    view.studio_appearance("One Dark", 14.0, cx);
                    window.dispatch_action(Box::new(OpenPalette), cx);
                }
                Scene::PaletteEnd => {
                    view.studio_appearance("One Dark", 14.0, cx);
                    view.studio_palette_last(window, cx);
                }
                Scene::Action(build) => {
                    view.studio_appearance("One Dark", 14.0, cx);
                    window.dispatch_action(build(), cx);
                }
                Scene::Settings(section) => {
                    view.studio_appearance("One Dark", 14.0, cx);
                    view.studio_settings_section(*section, window, cx);
                }
                Scene::SettingsLook(theme, size, section) => {
                    view.studio_reset(window, cx);
                    view.studio_appearance(theme, *size, cx);
                    view.studio_settings_section(*section, window, cx);
                }
                Scene::SettingsState(state) => {
                    view.studio_reset(window, cx);
                    view.studio_appearance("One Dark", 14.0, cx);
                    view.studio_settings_state(*state, window, cx);
                }
                Scene::Welcome(theme, size) => {
                    view.studio_appearance(theme, *size, cx);
                    view.studio_close_all(window, cx);
                }
                Scene::Git(theme, size, state) => {
                    view.studio_reset(window, cx);
                    view.studio_appearance(theme, *size, cx);
                    view.studio_git(*state, window, cx);
                }
                Scene::Ports(theme, size, width, state) => {
                    view.studio_reset(window, cx);
                    view.studio_appearance(theme, *size, cx);
                    view.studio_dock_width(*width, cx);
                    view.studio_ports(*state, window, cx);
                }
                Scene::Containers(theme, size, width, state) => {
                    view.studio_reset(window, cx);
                    view.studio_appearance(theme, *size, cx);
                    view.studio_dock_width(*width, cx);
                    view.studio_containers(*state, window, cx);
                }
                Scene::Hook(hook) => {
                    view.studio_appearance("One Dark", 14.0, cx);
                    hook(view, window, cx);
                }
            }
        });
        if prepared.is_err() {
            break;
        }
        timer(cx, SETTLE).await;
        let path = launch.shots.join(format!("{name}.png"));
        let result = handle.update(cx, |_, window, cx| {
            axf_ui::studio::capture_png(window, cx, &path)
        });
        match result {
            Ok(Ok((width, height))) => {
                tracing::info!("studio: {} ({width}×{height})", path.display());
            }
            Ok(Err(error)) => tracing::error!("studio: {name}: {error}"),
            Err(error) => {
                tracing::error!("studio: ventana cerrada: {error}");
                break;
            }
        }
    }
    cx.update(|cx| cx.quit());
}

/// Ventana + vista raíz: `open_window` de gpui-kit no da un `WindowHandle`
/// tipado.
#[derive(Clone)]
struct Target {
    handle: AnyWindowHandle,
    view: Entity<WorkspaceView>,
}

impl Target {
    fn update<R>(
        &self,
        cx: &mut AsyncApp,
        f: impl FnOnce(&mut WorkspaceView, &mut Window, &mut Context<'_, WorkspaceView>) -> R,
    ) -> anyhow::Result<R> {
        let view = self.view.clone();
        self.handle.update(cx, move |_, window, cx: &mut App| {
            view.update(cx, |view, cx| f(view, window, cx))
        })
    }
}

async fn timer(cx: &mut AsyncApp, duration: Duration) {
    cx.background_executor().timer(duration).await;
}
