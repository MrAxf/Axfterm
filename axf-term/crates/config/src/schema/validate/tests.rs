use super::*;
use crate::profiles::{Profile, ProfileId};
use crate::schema::{CustomAgent, KeyChords, parse_str};

fn field_of(error: ConfigError) -> String {
    match error {
        ConfigError::Field { field, .. } => field,
        other => panic!("error inesperado: {other}"),
    }
}

fn agent(id: &str) -> CustomAgent {
    CustomAgent {
        id: id.into(),
        label: "Aider".into(),
        binaries: vec!["aider".into()],
        script_markers: Vec::new(),
        icon: None,
        resume_args: vec!["--restore-chat-history".into()],
    }
}

#[test]
fn default_config_is_valid() {
    Config::default().validate().expect("default válido");
}

#[test]
fn ranges_are_reported_by_field() {
    let mut config = Config::default();
    config.ui.font_size = 99.0;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "ui.font_size"
    );

    let mut config = Config::default();
    config.terminal.scrollback_lines = 60_000;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "terminal.scrollback_lines"
    );

    let mut config = Config::default();
    config.agents.scan_interval_ms = 100;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "agents.scan_interval_ms"
    );
}

#[test]
fn profiles_are_validated_by_field() {
    let empty = Config::with_profiles(Vec::new(), Some(ProfileId::new("a")));
    assert_eq!(
        field_of(empty.validate().expect_err("sin perfiles")),
        "profiles"
    );

    let duplicate = Config::with_profiles(
        vec![Profile::new("a", "A", "cmd"), Profile::new("a", "B", "cmd")],
        None,
    );
    assert_eq!(
        field_of(duplicate.validate().expect_err("dup")),
        "profiles[1].id"
    );

    let missing = Config::with_profiles(
        vec![Profile::new("a", "A", "cmd")],
        Some(ProfileId::new("b")),
    );
    assert_eq!(
        field_of(missing.validate().expect_err("default")),
        "terminal.default_profile"
    );

    let bad = Config::with_profiles(vec![Profile::new("a", "A", "cmd \"sin cerrar")], None);
    assert_eq!(
        field_of(bad.validate().expect_err("cmd")),
        "profiles[0].command"
    );
}

#[test]
fn custom_agents_are_parsed_and_validated() {
    let source = r#"
[agents]
notify_on_attention = false

[[agents.custom]]
id = "aider"
label = "Aider"
binaries = ["aider", "aider.exe"]
icon = "tabler/robot"
resume_args = ["--restore-chat-history"]

[[agents.custom]]
id = "my-cli"
label = "Mi CLI"
script_markers = ["my-cli/dist/index.js"]

[[profiles]]
id = "a"
name = "A"
command = "cmd"
"#;
    let config = parse_str(source, "config.toml").expect("válida");
    assert!(!config.agents.notify_on_attention);
    assert_eq!(config.agents.custom.len(), 2);
    assert_eq!(config.agents.custom[0].binaries, vec!["aider", "aider.exe"]);
    assert!(config.agents.custom[1].binaries.is_empty());

    let mut config = Config::default();
    config.agents.custom = vec![agent("aider"), agent("aider")];
    assert_eq!(
        field_of(config.validate().expect_err("dup")),
        "agents.custom[1].id"
    );

    let mut nothing = agent("x");
    nothing.binaries.clear();
    let mut config = Config::default();
    config.agents.custom = vec![nothing];
    assert_eq!(
        field_of(config.validate().expect_err("sin binarios")),
        "agents.custom[0].binaries"
    );

    let mut config = Config::default();
    config.agents.custom = vec![agent("Con Espacios")];
    assert_eq!(
        field_of(config.validate().expect_err("slug")),
        "agents.custom[0].id"
    );
}

#[test]
fn keymap_shape_is_validated() {
    let mut config = Config::default();
    config
        .keymap
        .bindings
        .insert("tab.new".into(), KeyChords(vec!["  ".into()]));
    assert_eq!(
        field_of(config.validate().expect_err("vacío")),
        "keymap.tab.new"
    );

    let mut config = Config::default();
    config.keymap.unbind.push("con espacios".into());
    assert!(config.validate().is_err());

    let mut config = Config::default();
    config.keymap.bindings.insert(
        "pane.split-right".into(),
        KeyChords(vec!["ctrl-k ctrl-right".into()]),
    );
    config.validate().expect("secuencias de acordes válidas");
}

#[test]
fn cursor_style_is_parsed() {
    let source = "[terminal]\ncursor_style = \"bar\"\ncursor_blink = false\n[[profiles]]\nid = \"a\"\nname = \"A\"\ncommand = \"cmd\"\n";
    let config = parse_str(source, "config.toml").expect("válida");
    assert_eq!(config.terminal.cursor_style, super::super::CursorStyle::Bar);
    assert!(!config.terminal.cursor_blink);
    let bad = source.replace("bar", "beam");
    assert!(parse_str(&bad, "config.toml").is_err());
}
