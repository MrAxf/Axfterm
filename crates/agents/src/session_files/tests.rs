use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn file(id: &str, created: u64, modified: u64) -> SessionFile {
    SessionFile {
        id: id.into(),
        created: at(created),
        modified: at(modified),
    }
}

fn lookup(key: u64, started: u64) -> SessionLookup {
    SessionLookup {
        key,
        started: at(started),
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "axf-session-files-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    fs::create_dir_all(&dir).expect("carpeta temporal");
    dir
}

#[test]
fn each_process_gets_the_first_file_created_after_its_start() {
    let files = vec![file("a", 1_100, 1_200), file("b", 2_100, 2_200)];
    let mut found = assign(&[lookup(1, 1_000), lookup(2, 2_000)], files);
    found.sort();
    assert_eq!(found, vec![(1, "a".into()), (2, "b".into())]);
}

#[test]
fn a_late_first_prompt_does_not_steal_the_newer_process_file() {
    // A arrancó antes pero escribió su primer mensaje después que B.
    let files = vec![file("de-b", 2_100, 2_200), file("de-a", 3_000, 3_100)];
    let mut found = assign(&[lookup(1, 1_000), lookup(2, 2_000)], files);
    found.sort();
    assert_eq!(found, vec![(1, "de-a".into()), (2, "de-b".into())]);
}

#[test]
fn a_resumed_session_falls_back_to_the_file_written_while_alive() {
    let files = vec![file("vieja", 100, 200), file("reanudada", 500, 1_500)];
    let found = assign(&[lookup(1, 1_000)], files);
    assert_eq!(found, vec![(1, "reanudada".into())]);
}

#[test]
fn no_file_written_since_start_means_no_session() {
    let found = assign(&[lookup(1, 1_000)], vec![file("vieja", 100, 200)]);
    assert!(found.is_empty());
}

#[test]
fn claude_encodes_the_cwd_like_the_cli() {
    assert_eq!(
        claude::encode_cwd(r"C:\Proyectos\axfterm"),
        "C--Proyectos-axfterm"
    );
    assert_eq!(
        claude::encode_cwd(r"C:\Users\Juan Andrés\"),
        "C--Users-Juan-Andr-s"
    );
    assert_eq!(claude::encode_cwd("/home/ana/app"), "-home-ana-app");
}

#[test]
fn claude_sessions_need_a_user_message() {
    let home = temp_dir("claude");
    let project = home.join(".claude").join("projects").join("C--app");
    fs::create_dir_all(&project).expect("proyecto");
    let with_user = "0f8b7c1e-2a1d-4c55-9a8e-1b2c3d4e5f60";
    let empty = "1f8b7c1e-2a1d-4c55-9a8e-1b2c3d4e5f60";
    fs::write(
        project.join(format!("{with_user}.jsonl")),
        "{\"type\":\"mode\"}\n{\"type\":\"user\",\"cwd\":\"C:\\\\app\"}\n",
    )
    .expect("sesión");
    fs::write(
        project.join(format!("{empty}.jsonl")),
        "{\"type\":\"mode\"}\n",
    )
    .expect("vacía");
    fs::write(project.join("notas.jsonl"), "{\"type\":\"user\"}\n").expect("ajeno");

    let roots = SessionRoots::for_home(&home);
    let started = SystemTime::now() - Duration::from_secs(60);
    let found = find_sessions(
        &AgentKind::new("claude-code"),
        &roots,
        r"C:\app",
        &[SessionLookup { key: 7, started }],
    );
    assert_eq!(found, vec![(7, with_user.to_owned())]);
    let _ = fs::remove_dir_all(home);
}

#[test]
fn codex_matches_the_session_meta_cwd() {
    let home = temp_dir("codex");
    let now = SystemTime::now();
    let today = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
        / 86_400;
    let (year, month, day) = codex::civil_from_days(today);
    let dir = home
        .join(".codex")
        .join("sessions")
        .join(format!("{year:04}"))
        .join(format!("{month:02}"))
        .join(format!("{day:02}"));
    fs::create_dir_all(&dir).expect("día");
    let mine = "019eff5c-befb-7b41-a465-f22a456b34d1";
    let other = "019eff5c-befb-7b41-a465-f22a456b34d2";
    let meta = |id: &str, cwd: &str| {
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":{}}}}}\n",
            serde_json::to_string(cwd).expect("json")
        )
    };
    fs::write(
        dir.join(format!("rollout-x-{mine}.jsonl")),
        meta(mine, r"C:\Proyectos\App\"),
    )
    .expect("propia");
    fs::write(
        dir.join(format!("rollout-y-{other}.jsonl")),
        meta(other, r"C:\otro"),
    )
    .expect("ajena");

    let roots = SessionRoots::for_home(&home);
    let found = find_sessions(
        &AgentKind::new("codex"),
        &roots,
        r"c:\proyectos\app",
        &[SessionLookup {
            key: 1,
            started: now - Duration::from_secs(60),
        }],
    );
    assert_eq!(found, vec![(1, mine.to_owned())]);
    let _ = fs::remove_dir_all(home);
}

#[test]
fn civil_dates_are_correct() {
    assert_eq!(codex::civil_from_days(0), (1970, 1, 1));
    assert_eq!(codex::civil_from_days(19_723), (2024, 1, 1));
    assert_eq!(codex::civil_from_days(20_629), (2026, 6, 25));
}

#[test]
fn agents_without_files_have_no_locator() {
    assert!(has_session_files(&AgentKind::new("claude-code")));
    assert!(!has_session_files(&AgentKind::new("agy")));
}
