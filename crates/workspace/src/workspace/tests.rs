//! Tests de los invariantes del agregado `Workspace`.

use std::path::PathBuf;

use axf_config::ProfileId;

use super::*;
use crate::WorkspaceError;
use crate::layout::{Branch, Direction, MIN_RATIO, SplitAxis};
use crate::project::ProjectHost;

const PROFILE_TITLE: &str = "Shell";

fn temp_project(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("axf-workspace-model-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("carpeta temporal");
    dir
}

fn profile() -> ProfileId {
    ProfileId::new("pwsh")
}

fn add_local(workspace: &mut Workspace, name: &str) -> ProjectId {
    workspace
        .add_project(temp_project(name), ProjectHost::Local, None)
        .expect("registra proyecto")
}

fn open(workspace: &mut Workspace, project: ProjectId, pane: Option<PaneId>) -> NewTab {
    workspace
        .open_tab(project, profile(), PROFILE_TITLE, pane)
        .expect("abre pestaña")
}

fn workspace_with_project(name: &str) -> (Workspace, ProjectId, NewTab) {
    let mut workspace = Workspace::new();
    let project = add_local(&mut workspace, name);
    let tab = open(&mut workspace, project, None);
    (workspace, project, tab)
}

#[test]
fn empty_workspace_is_valid() {
    let workspace = Workspace::empty();
    assert_eq!(workspace.layout().leaves().len(), 1);
    assert_eq!(workspace.tab_count(), 0);
    assert_eq!(workspace.focused().tab, None);
    assert_eq!(workspace.current_project(), None);
}

#[test]
fn adding_the_same_root_is_deduplicated_and_expands_it() {
    let root = temp_project("dedupe");
    let mut workspace = Workspace::new();
    let first = workspace
        .add_project(&root, ProjectHost::Local, None)
        .expect("registra");
    workspace.set_expanded(first, false).expect("pliega");
    let canonical = std::fs::canonicalize(&root).expect("canonicaliza");
    let second = workspace
        .add_project(canonical.join("."), ProjectHost::Local, Some(profile()))
        .expect("registra otra forma");
    assert_eq!(first, second);
    assert_eq!(workspace.projects().len(), 1);
    assert!(workspace.is_expanded(first));
    assert_eq!(
        workspace.project(first).expect("proyecto").default_profile,
        None,
        "un proyecto existente conserva su perfil"
    );
}

#[cfg(windows)]
#[test]
fn local_root_is_stored_without_the_verbatim_prefix() {
    let root = temp_project("friendly-root");
    let mut workspace = Workspace::new();
    let project = workspace
        .add_project(&root, ProjectHost::Local, None)
        .expect("registra");
    let stored = workspace.project(project).expect("proyecto").root.clone();
    let expected = axf_core::paths::normalize(&std::fs::canonicalize(&root).expect("canonicaliza"));
    assert_eq!(stored, expected);
    assert!(!stored.to_string_lossy().starts_with(r"\\?\"));
}

#[test]
fn wsl_projects_dedupe_by_host_and_root_and_need_a_profile() {
    let mut workspace = Workspace::new();
    let wsl = ProfileId::new("wsl-ubuntu");
    let ubuntu = ProjectHost::wsl("Ubuntu");
    let missing = workspace.add_project("/home/juan/app", ubuntu.clone(), None);
    assert!(matches!(missing, Err(WorkspaceError::InvalidHost { .. })));

    let project = workspace
        .add_project("/home/juan//app/", ubuntu.clone(), Some(wsl.clone()))
        .expect("registra WSL");
    let stored = workspace.project(project).expect("proyecto");
    assert_eq!(stored.root, PathBuf::from("/home/juan/app"));
    assert_eq!(stored.default_profile.as_ref(), Some(&wsl));
    assert_eq!(stored.name, "app");

    let again = workspace
        .add_project("/home/juan/app", ubuntu, None)
        .expect("reapertura");
    assert_eq!(again, project);
    let other = workspace
        .add_project("/home/juan/app", ProjectHost::wsl("Debian"), Some(wsl))
        .expect("otra distro");
    assert_ne!(other, project);
    assert_eq!(workspace.projects().len(), 2);
}

#[test]
fn projects_can_be_renamed_reordered_and_folded() {
    let mut workspace = Workspace::new();
    let a = add_local(&mut workspace, "order-a");
    let b = add_local(&mut workspace, "order-b");
    workspace.move_project(b, 0).expect("mueve");
    let order: Vec<_> = workspace
        .projects()
        .iter()
        .map(|project| project.id)
        .collect();
    assert_eq!(order, vec![b, a]);

    workspace.rename_project(a, "  Alfa ").expect("renombra");
    assert_eq!(workspace.project(a).expect("proyecto").name, "Alfa");
    assert_eq!(
        workspace.rename_project(a, " "),
        Err(WorkspaceError::EmptyProjectName)
    );

    assert!(workspace.is_expanded(a));
    assert_eq!(workspace.toggle_expanded(a), Ok(false));
    assert!(workspace.collapsed_projects().contains(&a));
    // Abrir una pestaña despliega su proyecto.
    open(&mut workspace, a, None);
    assert!(workspace.is_expanded(a));

    workspace.set_expanded(b, false).expect("pliega");
    workspace.remove_project(b).expect("quita");
    assert!(workspace.collapsed_projects().is_empty());
}

#[test]
fn split_and_close_collapse_the_tree() {
    let (mut workspace, _project, tab) = workspace_with_project("split");
    let pane = tab.pane;
    let new_pane = workspace
        .split_pane(pane, SplitAxis::Horizontal, Branch::Second, None)
        .expect("divide");
    assert_eq!(workspace.layout().leaves(), vec![pane, new_pane]);
    assert_eq!(workspace.focused().pane, new_pane);

    let closed = workspace.close_pane(new_pane).expect("cierra panel");
    assert!(closed.is_empty());
    assert_eq!(workspace.layout().leaves(), vec![pane]);
    assert_eq!(workspace.focused().pane, pane);
    assert_eq!(workspace.focused().tab, Some(tab.tab));
}

#[test]
fn closing_the_last_pane_keeps_it_empty() {
    let (mut workspace, _project, tab) = workspace_with_project("last-pane");
    let closed = workspace.close_pane(tab.pane).expect("cierra");
    assert_eq!(closed, vec![tab.tab]);
    assert_eq!(workspace.layout().leaves(), vec![tab.pane]);
    assert_eq!(workspace.tab_count(), 0);
    assert_eq!(workspace.focused().tab, None);
}

#[test]
fn moving_a_tab_keeps_project_terminal_and_collapses_the_source() {
    let (mut workspace, project, first) = workspace_with_project("move-tab");
    let original = workspace.tab(first.tab).expect("tab").clone();
    let second_pane = workspace
        .split_pane(first.pane, SplitAxis::Vertical, Branch::Second, None)
        .expect("split");
    let second = open(&mut workspace, project, Some(second_pane));

    workspace
        .move_tab(first.tab, second_pane, 0)
        .expect("mueve");
    assert_eq!(workspace.tab(first.tab), Some(&original));
    assert_eq!(workspace.focused().tab, Some(first.tab));
    assert_eq!(workspace.focused().pane, second_pane);
    assert_eq!(workspace.layout().leaves(), vec![second_pane]);
    assert_eq!(
        workspace.pane(second_pane).expect("panel").tabs,
        vec![first.tab, second.tab]
    );
}

#[test]
fn split_with_a_tab_places_the_new_pane_on_the_requested_side() {
    let (mut workspace, project, first) = workspace_with_project("split-with-tab");
    let second = open(&mut workspace, project, Some(first.pane));
    let terminal = second.terminal;

    let new_pane = workspace
        .split_pane(
            first.pane,
            SplitAxis::Horizontal,
            Branch::First,
            Some(second.tab),
        )
        .expect("divide con pestaña");

    assert_eq!(workspace.layout().leaves(), vec![new_pane, first.pane]);
    assert_eq!(workspace.focused().pane, new_pane);
    assert_eq!(workspace.focused().tab, Some(second.tab));
    assert_eq!(
        workspace.tab(second.tab).expect("tab").terminal_id,
        terminal
    );
    assert_eq!(
        workspace.pane(first.pane).expect("panel original").tabs,
        vec![first.tab]
    );
}

#[test]
fn split_with_the_only_tab_collapses_the_empty_source() {
    let (mut workspace, _project, first) = workspace_with_project("split-only-tab");
    let new_pane = workspace
        .split_pane(
            first.pane,
            SplitAxis::Vertical,
            Branch::Second,
            Some(first.tab),
        )
        .expect("divide con pestaña");
    assert_eq!(workspace.layout().leaves(), vec![new_pane]);
    assert_eq!(workspace.focused().tab, Some(first.tab));
}

#[test]
fn split_rejects_unknown_tabs_without_touching_the_layout() {
    let (mut workspace, _project, first) = workspace_with_project("split-unknown");
    let error = workspace
        .split_pane(
            first.pane,
            SplitAxis::Vertical,
            Branch::Second,
            Some(TabId::new(999)),
        )
        .expect_err("pestaña desconocida");
    assert_eq!(error, WorkspaceError::UnknownTab(TabId::new(999)));
    assert_eq!(workspace.layout().leaves(), vec![first.pane]);
}

#[test]
fn tab_resume_is_stored_taken_and_not_duplicated() {
    let (mut workspace, _project, first) = workspace_with_project("resume");
    let agent = crate::AgentResume {
        kind: "claude-code".into(),
        session_id: Some("0f8b7c1e-2a1d-4c55-9a8e-1b2c3d4e5f60".into()),
        cwd: None,
    };
    assert!(workspace.set_tab_agent(first.tab, Some(agent.clone())));
    assert!(!workspace.set_tab_agent(first.tab, Some(agent.clone())));
    assert!(workspace.set_tab_pending_input(first.tab, Some("cargo test".into())));
    assert!(!workspace.set_tab_pending_input(first.tab, Some("cargo test".into())));

    // La sesión conserva lo que hay que reabrir.
    let restored = Workspace::from_session(workspace.to_session());
    let tab = restored.tab(first.tab).expect("pestaña restaurada");
    assert_eq!(tab.resume.agent.as_ref(), Some(&agent));

    workspace.set_tab_pending_input(first.tab, Some("cargo test".into()));
    let copy = workspace.duplicate_tab(first.tab).expect("duplica");
    assert!(workspace.tab(copy.tab).expect("copia").resume.is_empty());

    let taken = workspace.take_tab_resume(first.tab);
    assert_eq!(taken.agent, Some(agent));
    assert!(workspace.tab(first.tab).expect("pestaña").resume.is_empty());
}

#[test]
fn duplicate_preserves_profile_project_and_cwd() {
    let (mut workspace, project, first) = workspace_with_project("duplicate");
    assert!(workspace.set_tab_cwd(first.tab, Some("C:\\src".into())));
    let copy = workspace.duplicate_tab(first.tab).expect("duplica");
    let original = workspace.tab(first.tab).expect("original");
    let duplicate = workspace.tab(copy.tab).expect("copia");
    assert_eq!(duplicate.project_id, project);
    assert_eq!(duplicate.profile_id, original.profile_id);
    assert_eq!(duplicate.cwd.as_deref(), Some("C:\\src"));
    assert_ne!(duplicate.terminal_id, original.terminal_id);
    assert_eq!(
        workspace.pane(first.pane).expect("panel").tabs,
        vec![first.tab, copy.tab]
    );
}

#[test]
fn closing_the_active_tab_focuses_right_neighbor_then_left() {
    let (mut workspace, project, first) = workspace_with_project("neighbors");
    let second = open(&mut workspace, project, None);
    let third = open(&mut workspace, project, None);
    workspace.focus_tab(second.tab).expect("foco");

    workspace.close_tab(second.tab).expect("cierra");
    assert_eq!(workspace.focused().tab, Some(third.tab));
    workspace.close_tab(third.tab).expect("cierra");
    assert_eq!(workspace.focused().tab, Some(first.tab));
}

#[test]
fn closing_a_tab_elsewhere_does_not_steal_focus() {
    let (mut workspace, project, first) = workspace_with_project("close-elsewhere");
    let right = workspace
        .split_pane(first.pane, SplitAxis::Horizontal, Branch::Second, None)
        .expect("split");
    let other = open(&mut workspace, project, Some(right));
    workspace.focus_tab(first.tab).expect("foco");

    workspace.close_tab(other.tab).expect("cierra");
    assert_eq!(workspace.layout().leaves(), vec![first.pane]);
    assert_eq!(workspace.focused().tab, Some(first.tab));
}

#[test]
fn removing_a_project_closes_its_tabs_and_keeps_others() {
    let (mut workspace, project_a, _) = workspace_with_project("remove-a");
    let project_b = add_local(&mut workspace, "remove-b");
    let tab_b = open(&mut workspace, project_b, None);

    let closed = workspace.remove_project(project_a).expect("quita a");
    assert_eq!(closed.len(), 1);
    assert!(workspace.tabs_of_project(project_a).is_empty());
    assert_eq!(workspace.current_project(), Some(project_b));
    assert_eq!(workspace.focused().tab, Some(tab_b.tab));
    assert!(workspace.project(project_a).is_none());
}

#[test]
fn focusing_a_tab_selects_its_project() {
    let (mut workspace, project_a, tab_a) = workspace_with_project("focus-a");
    let project_b = add_local(&mut workspace, "focus-b");
    let tab_b = open(&mut workspace, project_b, None);

    assert_eq!(workspace.current_project(), Some(project_b));
    workspace.focus_tab(tab_a.tab).expect("enfoca a");
    assert_eq!(workspace.current_project(), Some(project_a));
    workspace
        .focus_pane(tab_b.pane)
        .expect("enfoca el panel de b");
    assert_eq!(workspace.current_project(), Some(project_b));
    assert_eq!(workspace.focused().tab, Some(tab_b.tab));
    assert_ne!(tab_a.pane, tab_b.pane, "cada proyecto tiene sus paneles");
}

#[test]
fn focus_neighbor_follows_the_layout_geometry() {
    let (mut workspace, project, first) = workspace_with_project("neighbor");
    let right = workspace
        .split_pane(first.pane, SplitAxis::Horizontal, Branch::Second, None)
        .expect("split");
    let tab = open(&mut workspace, project, Some(right));
    workspace.focus_pane(first.pane).expect("foco");

    assert_eq!(
        workspace.neighbor(first.pane, Direction::Right),
        Some(right)
    );
    assert_eq!(workspace.focus_neighbor(Direction::Right), Some(right));
    assert_eq!(workspace.focused().tab, Some(tab.tab));
    assert_eq!(workspace.focus_neighbor(Direction::Right), None);
    assert_eq!(workspace.focused().pane, right);
}

#[test]
fn rename_blocks_shell_titles_and_reset_restores_the_auto_title() {
    let (mut workspace, _project, tab) = workspace_with_project("rename");
    assert!(workspace.set_tab_title(tab.tab, "desde OSC"));
    assert_eq!(workspace.tab(tab.tab).expect("tab").title, "desde OSC");

    workspace.rename_tab(tab.tab, "Mi shell").expect("renombra");
    assert!(!workspace.set_tab_title(tab.tab, "otra vez OSC"));
    assert_eq!(workspace.tab(tab.tab).expect("tab").title, "Mi shell");
    assert_eq!(
        workspace.rename_tab(tab.tab, "  "),
        Err(WorkspaceError::EmptyTitle)
    );

    workspace.reset_tab_title(tab.tab).expect("reset");
    assert_eq!(workspace.tab(tab.tab).expect("tab").title, PROFILE_TITLE);
}

#[test]
fn tab_cwd_ignores_blank_values_and_reports_changes() {
    let (mut workspace, _project, tab) = workspace_with_project("cwd");
    assert!(workspace.set_tab_cwd(tab.tab, Some("/home/juan".into())));
    assert!(!workspace.set_tab_cwd(tab.tab, Some("/home/juan".into())));
    assert!(workspace.set_tab_cwd(tab.tab, Some(" ".into())));
    assert_eq!(workspace.tab(tab.tab).expect("tab").cwd, None);
    assert!(!workspace.set_tab_cwd(TabId::new(999), Some("/".into())));
}

#[test]
fn set_split_ratio_clamps() {
    let (mut workspace, _project, tab) = workspace_with_project("ratio");
    workspace
        .split_pane(tab.pane, SplitAxis::Horizontal, Branch::Second, None)
        .expect("split");
    assert!(workspace.set_split_ratio(&[], 0.99));
    assert_eq!(workspace.layout().ratio_at(&[]), Some(1.0 - MIN_RATIO));
    assert!(!workspace.set_split_ratio(&[Branch::First], 0.5));
}

#[test]
fn repair_drops_dangling_tabs_and_orphan_panes() {
    let (mut workspace, project, tab) = workspace_with_project("repair");
    // Estado corrupto: pestaña en un panel fuera del árbol y foco inválido.
    let orphan = PaneId::new(999);
    workspace.panes.insert(
        orphan,
        Pane {
            tabs: vec![tab.tab],
            active: Some(tab.tab),
        },
    );
    workspace
        .panes
        .get_mut(&tab.pane)
        .expect("panel")
        .tabs
        .clear();
    workspace.visible.focus = PaneId::new(9999);
    workspace.repair();

    assert!(workspace.tab(tab.tab).is_none());
    assert!(workspace.pane(orphan).is_none());
    assert!(workspace.project(project).is_some());
    assert_eq!(
        workspace.focused(),
        Focus {
            pane: tab.pane,
            tab: None
        }
    );
}

#[test]
fn repair_merges_duplicate_roots_and_reassigns_their_tabs() {
    let (mut workspace, project, tab) = workspace_with_project("dup-root");
    let root = workspace.project(project).expect("proyecto").root.clone();
    let duplicate = ProjectId::new(999);
    workspace
        .projects
        .push(Project::new(duplicate, root, "duplicado".into()));
    let mut copy = workspace.tab(tab.tab).expect("tab").clone();
    copy.project_id = duplicate;
    copy.terminal_id = TerminalId::new(1000);
    let copy_id = TabId::new(1000);
    workspace.tabs.insert(copy_id, copy);
    workspace
        .panes
        .get_mut(&tab.pane)
        .expect("panel")
        .tabs
        .push(copy_id);
    workspace.repair();

    assert!(workspace.project(duplicate).is_none());
    assert_eq!(workspace.tab(copy_id).expect("copia").project_id, project);
    assert!(workspace.counters().clone().take_tab().get() > 1000);
}

#[cfg(windows)]
#[test]
fn repair_normalizes_verbatim_roots() {
    let (mut workspace, project, _tab) = workspace_with_project("repair-verbatim");
    let friendly = workspace.project(project).expect("proyecto").root.clone();
    workspace.projects[0].root = PathBuf::from(format!(r"\\?\{}", friendly.display()));
    let duplicate = ProjectId::new(999);
    workspace.projects.push(Project::new(
        duplicate,
        friendly.clone(),
        "duplicado".into(),
    ));
    workspace.repair();

    assert_eq!(workspace.project(project).expect("proyecto").root, friendly);
    assert!(workspace.project(duplicate).is_none());
}

#[test]
fn projects_move_relative_to_an_anchor() {
    let mut workspace = Workspace::new();
    let a = add_local(&mut workspace, "rel-a");
    let b = add_local(&mut workspace, "rel-b");
    let c = add_local(&mut workspace, "rel-c");
    let order = |workspace: &Workspace| -> Vec<ProjectId> {
        workspace
            .projects()
            .iter()
            .map(|project| project.id)
            .collect()
    };

    workspace.move_project_relative(a, c, true).expect("baja");
    assert_eq!(order(&workspace), vec![b, c, a]);
    workspace.move_project_relative(a, b, false).expect("sube");
    assert_eq!(order(&workspace), vec![a, b, c]);
    workspace.move_project_relative(a, b, true).expect("tras b");
    assert_eq!(order(&workspace), vec![b, a, c]);
    workspace
        .move_project_relative(a, a, false)
        .expect("sobre sí");
    assert_eq!(order(&workspace), vec![b, a, c]);
}

#[test]
fn sidebar_order_is_independent_of_panes() {
    let mut workspace = Workspace::new();
    let project = add_local(&mut workspace, "sidebar-order");
    let other = add_local(&mut workspace, "sidebar-other");
    let first = open(&mut workspace, project, None).tab;
    let second = open(&mut workspace, project, None).tab;
    let third = open(&mut workspace, project, None).tab;
    let foreign = open(&mut workspace, other, None).tab;
    assert_eq!(
        workspace.sidebar_tabs_of_project(project),
        vec![first, second, third]
    );

    workspace
        .move_sidebar_tab(third, first, false)
        .expect("al principio");
    assert_eq!(
        workspace.sidebar_tabs_of_project(project),
        vec![third, first, second]
    );
    // Los paneles no cambian.
    assert_eq!(
        workspace.tabs_of_project(project),
        vec![first, second, third]
    );

    workspace
        .move_sidebar_tab(third, second, true)
        .expect("al final");
    assert_eq!(
        workspace.sidebar_tabs_of_project(project),
        vec![first, second, third]
    );
    assert_eq!(
        workspace.move_sidebar_tab(first, foreign, false),
        Err(WorkspaceError::CrossProjectMove {
            tab: first,
            project: other
        })
    );

    let copy = workspace.duplicate_tab(first).expect("duplica").tab;
    assert_eq!(
        workspace.sidebar_tabs_of_project(project),
        vec![first, copy, second, third]
    );
    workspace.close_tab(second).expect("cierra");
    assert_eq!(
        workspace.sidebar_tabs_of_project(project),
        vec![first, copy, third]
    );
    assert_eq!(workspace.sidebar_tabs_of_project(other), vec![foreign]);
}

#[test]
fn sidebar_order_survives_the_session_and_is_repaired() {
    let mut workspace = Workspace::new();
    let project = add_local(&mut workspace, "sidebar-session");
    let first = open(&mut workspace, project, None).tab;
    let second = open(&mut workspace, project, None).tab;
    workspace
        .move_sidebar_tab(second, first, false)
        .expect("reordena");

    let restored = Workspace::from_session(workspace.to_session());
    assert_eq!(
        restored.sidebar_tabs_of_project(project),
        vec![second, first]
    );

    // Ids desconocidos y duplicados se descartan; las que faltan van al final.
    let mut session = workspace.to_session();
    session.sidebar_order = vec![TabId::new(999), second, second];
    let repaired = Workspace::from_session(session);
    assert_eq!(repaired.to_session().sidebar_order, vec![second]);
    assert_eq!(
        repaired.sidebar_tabs_of_project(project),
        vec![second, first]
    );
}

/// Dos proyectos: `a` con dos paneles y `b`, el visible, con uno.
fn two_projects(name: &str) -> (Workspace, [ProjectId; 2], [NewTab; 3]) {
    let (mut workspace, a, left) = workspace_with_project(&format!("{name}-a"));
    let right = workspace
        .split_pane(left.pane, SplitAxis::Horizontal, Branch::Second, None)
        .expect("divide");
    let right = open(&mut workspace, a, Some(right));
    workspace.set_split_ratio(&[], 0.3);
    workspace.focus_tab(left.tab).expect("foco");
    let b = add_local(&mut workspace, &format!("{name}-b"));
    let other = open(&mut workspace, b, None);
    (workspace, [a, b], [left, right, other])
}

#[test]
fn each_project_keeps_its_own_layout() {
    let (mut workspace, [a, b], [left, right, other]) = two_projects("own-layout");
    assert_eq!(workspace.current_project(), Some(b));
    assert_eq!(workspace.layout().leaves(), vec![other.pane]);
    assert_eq!(workspace.tabs_of_project(a), vec![left.tab, right.tab]);

    workspace.select_project(a).expect("vuelve a a");
    assert_eq!(workspace.layout().leaves(), vec![left.pane, right.pane]);
    assert_eq!(workspace.layout().ratio_at(&[]), Some(0.3));
    assert_eq!(workspace.focused().tab, Some(left.tab));
    assert_eq!(workspace.tabs_of_project(b), vec![other.tab]);
    assert_eq!(
        workspace.select_project(ProjectId::new(999)),
        Err(WorkspaceError::UnknownProject(ProjectId::new(999)))
    );
}

#[test]
fn a_project_without_tabs_shows_an_empty_pane() {
    let (mut workspace, a, tab) = workspace_with_project("empty-select-a");
    let empty = add_local(&mut workspace, "empty-select-b");
    assert_eq!(workspace.current_project(), Some(a), "añadir no cambia");

    workspace.select_project(empty).expect("selecciona");
    assert_eq!(workspace.current_project(), Some(empty));
    assert_eq!(workspace.focused().tab, None);
    assert_ne!(workspace.focused().pane, tab.pane);
    assert_eq!(workspace.tab_count(), 1);
}

#[test]
fn closing_hidden_tabs_does_not_touch_the_visible_project() {
    let (mut workspace, [a, b], [left, right, other]) = two_projects("close-hidden");
    let focus = workspace.focused();
    workspace.close_tab(left.tab).expect("cierra oculta");
    assert_eq!(workspace.focused(), focus);
    assert_eq!(workspace.current_project(), Some(b));
    assert_eq!(workspace.layout().leaves(), vec![other.pane]);

    assert_eq!(workspace.close_pane(right.pane), Ok(vec![right.tab]));
    assert_eq!(workspace.focused(), focus);
    workspace.select_project(a).expect("selecciona");
    assert_eq!(workspace.layout().leaves(), vec![right.pane]);
    assert_eq!(workspace.focused().tab, None);
}

#[test]
fn closing_the_last_tab_stays_in_the_project() {
    let (mut workspace, [_, b], [_, _, other]) = two_projects("close-last");
    workspace.close_tab(other.tab).expect("cierra");
    assert_eq!(workspace.current_project(), Some(b));
    assert_eq!(workspace.focused().tab, None);
}

#[test]
fn tabs_do_not_cross_projects() {
    let (mut workspace, [a, b], [left, _, other]) = two_projects("cross");
    let before = workspace.clone();
    let error = Err(WorkspaceError::CrossProjectMove {
        tab: left.tab,
        project: b,
    });
    assert_eq!(workspace.move_tab(left.tab, other.pane, 0), error);
    assert_eq!(
        workspace
            .split_pane(
                other.pane,
                SplitAxis::Vertical,
                Branch::First,
                Some(left.tab)
            )
            .map(|_| ()),
        error
    );
    assert_eq!(
        workspace.open_tab(a, profile(), PROFILE_TITLE, Some(other.pane)),
        Err(WorkspaceError::ForeignPane {
            pane: other.pane,
            project: a
        })
    );
    assert_eq!(workspace, before);
}

#[test]
fn removing_projects_discards_their_panes() {
    let (mut workspace, [a, b], [left, _, other]) = two_projects("remove-layout");
    let c = add_local(&mut workspace, "remove-layout-c");

    // El actual: pasa al siguiente.
    workspace.remove_project(b).expect("quita el actual");
    assert_eq!(workspace.current_project(), Some(c));
    assert!(workspace.pane(other.pane).is_none());

    // Uno oculto: el actual no cambia.
    workspace.remove_project(a).expect("quita el oculto");
    assert_eq!(workspace.current_project(), Some(c));
    assert!(workspace.pane(left.pane).is_none());

    // El último: queda un panel en blanco que adopta el próximo proyecto.
    workspace.remove_project(c).expect("quita el último");
    assert_eq!(workspace.current_project(), None);
    let blank = workspace.focused().pane;
    assert_eq!(workspace.panes.len(), 1);
    let d = add_local(&mut workspace, "remove-layout-d");
    assert_eq!(workspace.current_project(), Some(d));
    assert_eq!(open(&mut workspace, d, None).pane, blank);
}

#[test]
fn removing_the_last_project_in_order_selects_the_previous() {
    let (mut workspace, [a, b], [left, ..]) = two_projects("remove-previous");
    workspace.remove_project(b).expect("quita");
    assert_eq!(workspace.current_project(), Some(a));
    assert_eq!(workspace.focused().tab, Some(left.tab));
}

#[test]
fn neighbor_project_follows_the_sidebar_and_wraps() {
    let mut workspace = Workspace::new();
    assert_eq!(workspace.neighbor_project(1), None);
    let a = add_local(&mut workspace, "cycle-a");
    assert_eq!(workspace.neighbor_project(1), None, "no hay otro");
    let b = add_local(&mut workspace, "cycle-b");
    let c = add_local(&mut workspace, "cycle-c");
    assert_eq!(workspace.neighbor_project(1), Some(b));
    assert_eq!(workspace.neighbor_project(-1), Some(c));
    workspace.select_project(c).expect("selecciona");
    assert_eq!(workspace.neighbor_project(1), Some(a));
}

#[test]
fn repair_relocates_tabs_from_foreign_layouts() {
    let (mut workspace, [a, b], [left, right, other]) = two_projects("repair-foreign");
    // La pestaña de `b` aparece en un panel de `a`.
    let tabs = std::mem::take(&mut workspace.panes.get_mut(&other.pane).expect("panel").tabs);
    workspace
        .panes
        .get_mut(&left.pane)
        .expect("panel")
        .tabs
        .extend(tabs);
    workspace.repair();
    assert_eq!(workspace.tabs_of_project(a), vec![left.tab, right.tab]);
    assert_eq!(workspace.tabs_of_project(b), vec![other.tab]);
    assert_eq!(workspace.focused().tab, Some(other.tab));
}

#[test]
fn repair_merges_the_layouts_of_duplicate_projects() {
    let (mut workspace, [a, b], [left, right, other]) = two_projects("repair-merge");
    let root = workspace.project(a).expect("proyecto").root.clone();
    for project in &mut workspace.projects {
        project.root = root.clone();
    }
    workspace.repair();
    assert!(workspace.project(b).is_none());
    assert_eq!(workspace.current_project(), Some(a));
    let mut tabs = workspace.tabs_of_project(a);
    tabs.sort();
    assert_eq!(tabs, vec![left.tab, right.tab, other.tab]);
    assert_eq!(workspace.tab_count(), 3);
}

#[test]
fn repair_separates_layouts_that_share_panes() {
    let (mut workspace, [a, b], [left, right, other]) = two_projects("repair-shared");
    let layout = workspace.visible.clone();
    workspace.parked.insert(a, layout);
    workspace
        .panes
        .get_mut(&other.pane)
        .expect("panel")
        .tabs
        .extend([left.tab, right.tab]);
    workspace.repair();
    assert_eq!(workspace.tabs_of_project(b), vec![other.tab]);
    assert_eq!(workspace.tabs_of_project(a), vec![left.tab, right.tab]);
    let again = Workspace::from_session(workspace.to_session());
    assert_eq!(again, workspace, "restaurar es idempotente");
}

#[test]
fn background_tabs_do_not_move_the_focus() {
    let (mut workspace, project, first) = workspace_with_project("background");
    let hidden = add_local(&mut workspace, "background-hidden");
    let before = workspace.focused();

    let same = workspace
        .open_tab_background(project, profile(), PROFILE_TITLE)
        .expect("en el proyecto visible");
    let other = workspace
        .open_tab_background(hidden, profile(), PROFILE_TITLE)
        .expect("en uno que nunca se ha visto");
    assert_eq!(workspace.focused(), before);
    assert_eq!(before.tab, Some(first.tab));
    assert_eq!(workspace.current_project(), Some(project));
    assert_eq!(workspace.pane_of_tab(same.tab), Some(first.pane));
    assert_eq!(workspace.tabs_of_project(hidden), vec![other.tab]);

    workspace.select_project(hidden).expect("selecciona");
    assert_eq!(workspace.focused().tab, Some(other.tab), "panel vacío");
    assert!(matches!(
        workspace.open_tab_background(ProjectId::new(99), profile(), PROFILE_TITLE),
        Err(WorkspaceError::UnknownProject(_))
    ));
}
