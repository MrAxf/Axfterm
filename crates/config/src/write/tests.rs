use super::*;
use crate::fs_util::test_dir;
use crate::schema::KeyChords;
use std::path::PathBuf;

const BASE: &str = r#"# cabecera del usuario
schema_version = 1

[ui]
# tema preferido
theme = "One Dark"
font_size = 14.0
scale = 1.0

[terminal]
default_profile = "a"
font_size = 13.0
line_height = 1.0

[agents]
enabled = true # comentario en línea

# mi agente
[[agents.custom]]
id = "aider"
label = "Aider"
binaries = ["aider"]

[keymap]
# mis atajos
"tab.new" = "ctrl-alt-q"

[[profiles]]
# perfil base
id = "a"
name = "A"
command = "cmd /Q"
"#;

fn prepare(name: &str) -> (PathBuf, PathBuf, Config) {
    let dir = test_dir(name);
    let path = dir.join("config.toml");
    std::fs::write(&path, BASE).expect("escribe base");
    let base = parse_str(BASE, "base.toml").expect("config base válida");
    (dir, path, base)
}

#[test]
fn round_trip_preserves_comments_order_and_untouched_sections() {
    let (dir, path, base) = prepare("roundtrip");
    let mut draft = base.clone();
    draft.ui.font_size = 16.0;
    let text = write_config(&path, &base, &draft).expect("escribe");
    for comment in [
        "# cabecera del usuario",
        "# tema preferido",
        "# mis atajos",
        "# perfil base",
        "# mi agente",
        "# comentario en línea",
    ] {
        assert!(text.contains(comment), "falta {comment}");
    }
    assert!(text.contains("font_size = 16.0"));
    assert!(
        text.contains("[terminal]\ndefault_profile = \"a\"\nfont_size = 13.0\nline_height = 1.0")
    );
    assert!(text.find("[ui]") < text.find("[terminal]"));
    assert_eq!(std::fs::read_to_string(&path).expect("lee"), text);
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn terminal_and_agent_scalars_round_trip() {
    let (dir, path, base) = prepare("terminal");
    let mut draft = base.clone();
    draft.terminal.cursor_style = crate::schema::CursorStyle::Underline;
    draft.terminal.cursor_blink = false;
    draft.terminal.inline_images = false;
    draft.terminal.image_memory_mb = 256;
    draft.terminal.font_ligatures = false;
    draft.terminal.font_features = vec!["ss01".into(), "-calt".into()];
    draft.agents.notify_on_attention = false;
    draft.agents.scan_interval_ms = 1200;
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("cursor_style = \"underline\""));
    assert!(text.contains("inline_images = false"));
    assert!(text.contains("image_memory_mb = 256"));
    assert!(text.contains("font_ligatures = false"));
    assert!(text.contains("font_features = [\"ss01\", \"-calt\"]"));
    assert!(text.contains("enabled = true # comentario en línea"));
    assert!(text.contains("scan_interval_ms = 1200"));
    assert!(text.contains("# mi agente"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn custom_agents_keep_comments_and_order() {
    let (dir, path, base) = prepare("agents");
    let mut draft = base.clone();
    draft.agents.custom[0].label = "Aider CLI".into();
    let mut second = draft.agents.custom[0].clone();
    second.id = "otro".into();
    second.binaries = vec!["otro".into()];
    second.resume_args = vec!["--continue".into()];
    draft.agents.custom.push(second);
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("# mi agente"));
    assert!(text.contains("label = \"Aider CLI\""));
    assert!(text.find("id = \"aider\"") < text.find("id = \"otro\""));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);

    let reparsed = parse_str(&text, "releído").expect("válido");
    let mut cleared = reparsed.clone();
    cleared.agents.custom.clear();
    let text = write_config(&path, &reparsed, &cleared).expect("escribe");
    assert!(!text.contains("agents.custom"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), cleared);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn profile_edits_keep_the_profile_comment_and_order() {
    let (dir, path, base) = prepare("profiles");
    let mut draft = base.clone();
    draft.profiles[0].name = "Mi shell".into();
    draft
        .profiles
        .push(Profile::new("b", "B", "pwsh -NoLogo").with_icon("brand/powershell"));
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("# perfil base"));
    assert!(text.contains("name = \"Mi shell\""));
    assert!(text.find("id = \"a\"") < text.find("id = \"b\""));
    assert_eq!(
        parse_str(&text, "releído").expect("válido").profiles,
        draft.profiles
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn keymap_diff_adds_and_removes_entries_without_touching_comments() {
    let (dir, path, base) = prepare("keymap");
    let mut draft = base.clone();
    draft.keymap.bindings.remove("tab.new");
    draft.keymap.bindings.insert(
        "pane.split".into(),
        KeyChords(vec!["ctrl-shift-d".into(), "ctrl-alt-right".into()]),
    );
    draft.keymap.unbind = vec!["app.quit".into()];
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("# mis atajos"));
    assert!(!text.contains("ctrl-alt-q"));
    assert!(text.contains("\"pane.split\" = [\"ctrl-shift-d\", \"ctrl-alt-right\"]"));
    assert!(text.contains("unbind = [\"app.quit\"]"));
    assert_eq!(
        parse_str(&text, "releído").expect("válido").keymap,
        draft.keymap
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn missing_file_is_created_from_the_draft() {
    let dir = test_dir("missing");
    let path = dir.join("config.toml");
    let base = Config::default();
    let mut draft = base.clone();
    draft.ui.theme = "Monokai".into();
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert_eq!(parse_str(&text, "nuevo").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn append_profiles_skips_duplicates() {
    let (dir, path, _) = prepare("append");
    let added = append_profiles(
        &path,
        &[
            Profile::new("a", "Repetido por id", "otra"),
            Profile::new("b", "Mismo comando", "CMD /q"),
            Profile::new("wsl-ubuntu", "Ubuntu (WSL)", "wsl.exe -d Ubuntu"),
        ],
    )
    .expect("añade");
    assert_eq!(added, vec![ProfileId::new("wsl-ubuntu")]);
    let text = std::fs::read_to_string(&path).expect("lee");
    assert!(text.contains("# cabecera del usuario"));
    assert!(text.contains("# perfil base"));
    assert_eq!(
        parse_str(&text, "releído").expect("válido").profiles.len(),
        2
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn checked_write_refuses_a_file_that_changed() {
    let (dir, path, base) = prepare("conflict");
    let external = format!("{BASE}\n# cambio externo\n");
    std::fs::write(&path, &external).expect("cambio externo");
    let mut draft = base.clone();
    draft.ui.font_size = 16.0;
    let error = write_config_checked(&path, BASE, &base, &draft).expect_err("carrera");
    assert!(matches!(error, ConfigError::Conflict { .. }));
    assert_eq!(std::fs::read_to_string(&path).expect("lee"), external);
    let written = write_config_checked(&path, &external, &base, &draft).expect("escribe");
    assert!(written.contains("font_size = 16.0"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn invalid_draft_leaves_the_file_untouched() {
    let (dir, path, base) = prepare("invalid");
    let mut draft = base.clone();
    draft.ui.font_size = 99.0;
    let error = write_config(&path, &base, &draft).expect_err("rango inválido");
    assert!(matches!(error, ConfigError::Field { ref field, .. } if field == "ui.font_size"));
    assert_eq!(std::fs::read_to_string(&path).expect("lee"), BASE);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn agent_quota_and_custom_command_are_written() {
    let (dir, path, base) = prepare("agents-quota");
    let mut draft = base.clone();
    draft.agents.show_quota = false;
    draft.agents.fullscreen_tui = false;
    draft.agents.custom[0].command = Some("aider --model sonnet".into());
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("show_quota = false"));
    assert!(text.contains("fullscreen_tui = false"));
    assert!(text.contains("command = \"aider --model sonnet\""));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn file_rules_round_trip_with_nested_actions() {
    use crate::schema::{ActionCwd, FileAction, FileRule};
    let (dir, path, base) = prepare("files");
    let mut draft = base.clone();
    draft.files.show_hidden = true;
    draft.files.exclude = vec!["*.log".into()];
    draft.files.rules = vec![FileRule {
        id: "compose".into(),
        name: "Compose".into(),
        patterns: vec!["docker-compose*.yml".into()],
        actions: vec![
            FileAction {
                label: "Levantar".into(),
                command: "docker compose -f {path} up -d".into(),
                cwd: ActionCwd::Root,
                default: true,
            },
            FileAction {
                label: "Logs".into(),
                command: "docker compose -f {path} logs -f".into(),
                cwd: ActionCwd::FileDir,
                default: false,
            },
        ],
    }];
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("[[files.rules.actions]]"), "{text}");
    assert!(text.contains("cwd = \"file_dir\""));
    assert!(text.contains("# perfil base"));
    let reparsed = parse_str(&text, "releído").expect("válido");
    assert_eq!(reparsed, draft);

    let mut edited = reparsed.clone();
    edited.files.rules[0].actions.remove(1);
    edited.files.rules[0].actions[0].label = "Arriba".into();
    let text = write_config(&path, &reparsed, &edited).expect("escribe");
    assert!(!text.contains("Logs"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), edited);

    let mut cleared = edited.clone();
    cleared.files.rules.clear();
    let text = write_config(&path, &edited, &cleared).expect("escribe");
    assert!(!text.contains("files.rules"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), cleared);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn containers_section_round_trips() {
    let (dir, path, base) = prepare("containers");
    let mut draft = base.clone();
    draft.containers.enabled = false;
    draft.containers.cli = "podman".into();
    draft.containers.refresh_ms = 5000;
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("[containers]"));
    assert!(text.contains("cli = \"podman\""));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn git_section_round_trips() {
    let (dir, path, base) = prepare("git");
    let mut draft = base.clone();
    draft.git.pager = "delta --side-by-side".into();
    draft.git.sidebar_branch = false;
    draft.git.conventional_commits = false;
    draft.git.refresh_ms = 5000;
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("[git]"));
    assert!(text.contains("pager = \"delta --side-by-side\""));
    assert!(text.contains("conventional_commits = false"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ports_section_round_trips() {
    let (dir, path, base) = prepare("ports");
    let mut draft = base.clone();
    draft.ports.show_system = true;
    draft.ports.refresh_ms = 10_000;
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("[ports]"));
    assert!(text.contains("show_system = true"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ssh_section_round_trips_with_an_empty_exclude() {
    let (dir, path, base) = prepare("ssh");
    let mut draft = base.clone();
    draft.ssh.exclude.clear();
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("[ssh]"));
    assert!(text.contains("exclude = []"));
    assert_eq!(parse_str(&text, "releído").expect("válido"), draft);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ssh_profiles_write_a_table_instead_of_a_command() {
    let (dir, path, base) = prepare("ssh-profile");
    let target = crate::SshTarget {
        host: "prod.example.com".into(),
        user: Some("deploy".into()),
        port: Some(2222),
        identity: Some("~/.ssh/id prod".into()),
    };
    let profile = Profile::ssh("prod", "Producción", target, "ssh");
    let id = profile.id.clone();
    let text = upsert_profile(&path, &base, &profile).expect("añade");
    assert_eq!(text, std::fs::read_to_string(&path).expect("lee"));
    assert!(text.contains("# perfil base"), "conserva comentarios");
    assert!(text.contains("[profiles.ssh]"));
    assert!(text.contains("host = \"prod.example.com\""));
    assert!(!text.contains("-t -p"), "command no se escribe");
    let parsed = parse_str(&text, "releído").expect("válido");
    let read = parsed.profile(&id).expect("perfil");
    assert_eq!(
        read.command,
        "ssh -t -p 2222 -i \"~/.ssh/id prod\" deploy@prod.example.com"
    );

    // Reemplazar por id: menos campos, sin duplicar.
    let simpler = Profile::ssh("prod", "Prod", crate::SshTarget::new("prod"), "ssh");
    upsert_profile(&path, &base, &simpler).expect("reemplaza");
    let text = std::fs::read_to_string(&path).expect("lee");
    let parsed = parse_str(&text, "releído").expect("válido");
    assert_eq!(parsed.profiles.len(), 2);
    assert_eq!(parsed.profile(&id).expect("perfil").command, "ssh -t prod");
    assert!(!text.contains("port"));

    // Cambiar `[ssh] binary` re-deriva el comando de los perfiles SSH.
    let mut draft = parsed.clone();
    draft.ssh.binary = r"C:\OpenSSH\ssh.exe".into();
    let text = write_config(&path, &parsed, &draft).expect("escribe");
    let parsed = parse_str(&text, "releído").expect("válido");
    assert_eq!(
        parsed.profile(&id).expect("perfil").command,
        r"C:\OpenSSH\ssh.exe -t prod"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn upsert_creates_a_missing_file_from_the_fallback() {
    let (dir, path, base) = prepare("ssh-missing");
    std::fs::remove_file(&path).expect("borra");
    let profile = Profile::ssh("prod", "Prod", crate::SshTarget::new("prod"), "ssh");
    let text = upsert_profile(&path, &base, &profile).expect("crea");
    let parsed = parse_str(&text, "releído").expect("válido");
    let mut expected = base.clone();
    expected.upsert_profile(profile);
    assert_eq!(parsed, expected);
    let _ = std::fs::remove_dir_all(dir);
}
