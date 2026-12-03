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
    draft.agents.notify_on_attention = false;
    draft.agents.scan_interval_ms = 1200;
    let text = write_config(&path, &base, &draft).expect("escribe");
    assert!(text.contains("cursor_style = \"underline\""));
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
