//! Tests de persistencia de `session.json`.

use std::path::PathBuf;

use axf_config::ProfileId;

use super::*;
use crate::layout::{Branch, MIN_RATIO, SplitAxis};
use crate::project::ProjectHost;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "axf-workspace-session-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("carpeta temporal");
    dir
}

fn profile() -> ProfileId {
    ProfileId::new("pwsh")
}

/// Proyecto con una pestaña y el layout dividido en dos.
fn sample_workspace(name: &str) -> (Workspace, PathBuf) {
    let root = temp_dir(name);
    let mut workspace = Workspace::new();
    let project = workspace
        .add_project(&root, ProjectHost::Local, None)
        .expect("proyecto");
    let tab = workspace
        .open_tab(project, profile(), "PowerShell", None)
        .expect("pestaña");
    workspace
        .split_pane(tab.pane, SplitAxis::Vertical, Branch::Second, None)
        .expect("split");
    (workspace, root)
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).expect("lee")).expect("json")
}

fn write_json(path: &Path, value: &serde_json::Value) {
    std::fs::write(path, serde_json::to_vec_pretty(value).expect("json")).expect("escribe");
}

fn backups_in(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .expect("lee dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
        .count()
}

#[test]
fn round_trip_preserves_the_whole_workspace() {
    let (mut workspace, root) = sample_workspace("roundtrip");
    let empty = workspace
        .add_project(temp_dir("roundtrip-empty"), ProjectHost::Local, None)
        .expect("vacío");
    workspace.set_expanded(empty, false).expect("pliega");
    let tab = workspace.focused().tab;
    let first_tab = workspace.tabs_of_project(workspace.projects()[0].id)[0];
    workspace.set_tab_cwd(first_tab, Some("C:\\src".into()));
    let path = root.join("session.json");

    save_session(&path, &workspace.to_session()).expect("guarda");
    let loaded = load_session(&path).expect("carga").expect("existe");
    assert_eq!(loaded.version, SESSION_VERSION);
    let restored = Workspace::from_session(loaded);
    assert_eq!(restored, workspace);
    assert_eq!(restored.focused().tab, tab);
    assert!(!restored.is_expanded(empty));
    assert_eq!(
        restored.tab(first_tab).and_then(|tab| tab.cwd.as_deref()),
        Some("C:\\src")
    );
}

#[test]
fn session_file_has_a_flat_versioned_shape() {
    let (workspace, root) = sample_workspace("shape");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let value = read_json(&path);
    assert_eq!(value["version"], serde_json::json!(SESSION_VERSION));
    for key in [
        "projects",
        "layout",
        "panes",
        "tabs",
        "focus",
        "collapsed",
        "ids",
    ] {
        assert!(value.get(key).is_some(), "falta {key}");
    }
    let tab = value["tabs"]
        .as_object()
        .expect("tabs")
        .values()
        .next()
        .expect("tab");
    assert_eq!(tab["profile_id"], serde_json::json!("pwsh"));
    assert!(tab.get("cwd").is_none(), "sin cwd no se escribe");
}

#[test]
fn atomic_save_leaves_no_temporary_file() {
    let (workspace, root) = sample_workspace("atomic");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    save_session(&path, &workspace.to_session()).expect("sobrescribe");
    let leftovers: Vec<_> = std::fs::read_dir(&root)
        .expect("lee dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp."))
        .collect();
    assert!(leftovers.is_empty(), "temporales: {leftovers:?}");
}

#[test]
fn wsl_project_round_trips_with_host_and_profile() {
    let root = temp_dir("wsl-roundtrip");
    let mut workspace = Workspace::new();
    let project = workspace
        .add_project(
            "/home/juan/codigo/app",
            ProjectHost::wsl("Ubuntu"),
            Some(ProfileId::new("wsl-ubuntu")),
        )
        .expect("proyecto WSL");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let restored = load_or_recover(&path).workspace;
    let project = restored.project(project).expect("proyecto");
    assert_eq!(project.host, ProjectHost::wsl("Ubuntu"));
    assert_eq!(
        project.default_profile.as_ref().map(ProfileId::as_str),
        Some("wsl-ubuntu")
    );
    assert_eq!(project.root.to_string_lossy(), "/home/juan/codigo/app");
}

#[test]
fn ssh_projects_share_a_profile_and_round_trip() {
    let root = temp_dir("ssh-roundtrip");
    let mut workspace = Workspace::new();
    let prod = || Some(ProfileId::new("prod"));
    let app = workspace
        .add_project("~/app", ProjectHost::ssh("prod"), prod())
        .expect("proyecto SSH");
    let api = workspace
        .add_project("/srv/api", ProjectHost::ssh("prod"), prod())
        .expect("otro proyecto con el mismo perfil");
    assert_ne!(app, api);
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let restored = load_or_recover(&path).workspace;
    let project = restored.project(app).expect("proyecto");
    assert_eq!(project.host, ProjectHost::ssh("prod"));
    assert_eq!(project.root.to_string_lossy(), "~/app");
    assert_eq!(project.name, "app");
    let project = restored.project(api).expect("proyecto");
    assert_eq!(
        project.host.ssh_profile().map(ProfileId::as_str),
        Some("prod")
    );
    assert_eq!(project.root.to_string_lossy(), "/srv/api");
}

#[test]
fn missing_file_loads_an_empty_workspace_without_warning() {
    let root = temp_dir("missing");
    let load = load_or_recover(&root.join("session.json"));
    assert_eq!(load.workspace, Workspace::new());
    assert!(load.warning.is_none());
    assert!(!load.preserve_file);
}

#[test]
fn future_version_is_rejected_without_touching_the_file() {
    let (workspace, root) = sample_workspace("future");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let mut value = read_json(&path);
    value["version"] = serde_json::json!(SESSION_VERSION + 1);
    write_json(&path, &value);

    assert!(matches!(
        load_session(&path),
        Err(SessionError::UnsupportedVersion(_))
    ));
    let load = load_or_recover(&path);
    assert_eq!(load.workspace.tab_count(), 0);
    assert!(load.warning.is_some());
    assert!(load.preserve_file);
    assert!(path.exists(), "una versión futura no se mueve");
    assert_eq!(backups_in(&root), 0);
}

#[test]
fn corrupt_session_is_backed_up_and_starts_empty() {
    let root = temp_dir("corrupt");
    let path = root.join("session.json");
    std::fs::write(&path, b"{ esto no es json").expect("escribe");

    let load = load_or_recover(&path);
    assert_eq!(load.workspace.tab_count(), 0);
    assert!(load.warning.is_some());
    assert!(!load.preserve_file);
    assert!(!path.exists());
    assert_eq!(backups_in(&root), 1);
}

#[test]
fn version_zero_and_missing_version_are_treated_as_corrupt() {
    let root = temp_dir("bad-version");
    let path = root.join("session.json");
    std::fs::write(&path, br#"{"workspace":{}}"#).expect("escribe");
    assert!(matches!(
        load_session(&path),
        Err(SessionError::MissingVersion)
    ));
    std::fs::write(&path, br#"{"version":0}"#).expect("escribe");
    let load = load_or_recover(&path);
    assert!(load.warning.is_some());
    assert!(!load.preserve_file);
    assert_eq!(backups_in(&root), 1);
}

#[test]
fn oversized_session_is_rejected_before_parsing() {
    let root = temp_dir("oversized");
    let path = root.join("session.json");
    let file = std::fs::File::create(&path).expect("crea");
    file.set_len(MAX_SESSION_BYTES + 1).expect("trunca");
    drop(file);
    assert!(matches!(load_session(&path), Err(SessionError::Io(_))));
}

#[test]
fn loaded_session_is_repaired() {
    let (workspace, root) = sample_workspace("repair-load");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let mut value = read_json(&path);
    // Un ratio imposible, un foco a un panel inexistente y un plegado de un
    // proyecto que no existe.
    value["layout"]["value"]["ratio"] = serde_json::json!(99.0);
    value["focus"]["pane"] = serde_json::json!(9999);
    value["collapsed"] = serde_json::json!([4242]);
    write_json(&path, &value);

    let restored = load_or_recover(&path).workspace;
    assert_eq!(restored.layout().ratio_at(&[]), Some(1.0 - MIN_RATIO));
    let focus = restored.focused().pane;
    assert!(restored.layout().leaves().contains(&focus));
    assert!(restored.collapsed_projects().is_empty());
}

#[test]
fn stress_four_panes_twenty_tabs_three_projects_round_trip() {
    let mut workspace = Workspace::new();
    let projects: Vec<_> = (0..3)
        .map(|index| {
            workspace
                .add_project(
                    temp_dir(&format!("stress-{index}")),
                    ProjectHost::Local,
                    None,
                )
                .expect("proyecto")
        })
        .collect();
    // Un proyecto sin pestañas también sobrevive a la sesión.
    let empty = workspace
        .add_project(temp_dir("stress-empty"), ProjectHost::Local, None)
        .expect("vacío");

    let mut pane = workspace.focused().pane;
    for axis in [
        SplitAxis::Horizontal,
        SplitAxis::Vertical,
        SplitAxis::Horizontal,
    ] {
        pane = workspace
            .split_pane(pane, axis, Branch::Second, None)
            .expect("split");
    }
    let leaves = workspace.layout().leaves();
    assert_eq!(leaves.len(), 4);
    while workspace.tab_count() < 20 {
        let count = workspace.tab_count();
        workspace
            .open_tab(
                projects[count % projects.len()],
                profile(),
                "PowerShell",
                Some(leaves[count % leaves.len()]),
            )
            .expect("pestaña");
    }

    // Mezcla de proyectos en un panel y movimiento entre paneles.
    let first = workspace.tabs_of_project(projects[0])[0];
    workspace.move_tab(first, leaves[3], 0).expect("mueve");

    let root = temp_dir("stress-session");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    let restored = load_or_recover(&path).workspace;
    assert_eq!(restored, workspace);
    assert_eq!(restored.tab_count(), 20);
    assert_eq!(restored.layout().leaves(), leaves);
    assert!(restored.project(empty).is_some());
    assert_eq!(restored.focused().tab, Some(first));
}

#[test]
fn window_state_round_trips_and_old_sessions_load_without_it() {
    let (mut workspace, root) = sample_workspace("window-state");
    let path = root.join("session.json");
    save_session(&path, &workspace.to_session()).expect("guarda");
    assert!(read_json(&path).get("window").is_none());
    assert_eq!(load_or_recover(&path).workspace.window(), None);

    let state = crate::WindowState {
        x: -1800.0,
        y: 40.0,
        width: 1280.0,
        height: 800.0,
        maximized: true,
        display: Some("monitor".into()),
    };
    workspace.set_window(Some(state.clone()));
    save_session(&path, &workspace.to_session()).expect("guarda");
    let restored = load_or_recover(&path).workspace;
    assert_eq!(restored.window(), Some(&state));
    assert_eq!(restored, workspace);
}
