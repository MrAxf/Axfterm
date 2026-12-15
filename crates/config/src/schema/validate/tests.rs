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
        command: None,
        resume_args: vec!["--restore-chat-history".into()],
        resume_session_args: Vec::new(),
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
    config.terminal.image_memory_mb = 4;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "terminal.image_memory_mb"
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
fn font_features_are_validated() {
    let mut config = Config::default();
    assert!(config.terminal.font_ligatures);
    config.terminal.font_features = vec!["ss01".into(), "cv05=2".into(), "-calt".into()];
    assert!(config.validate().is_ok());

    config.terminal.font_features.push("ligadura".into());
    assert_eq!(
        field_of(config.validate().expect_err("etiqueta")),
        "terminal.font_features"
    );

    let mut config = Config::default();
    config.terminal.font_features = vec!["zero".into(); crate::MAX_FONT_FEATURES + 1];
    assert_eq!(
        field_of(config.validate().expect_err("tope")),
        "terminal.font_features"
    );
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

#[test]
fn agent_commands_are_validated() {
    let mut profile = Profile::new("pwsh", "PowerShell", "pwsh.exe");
    profile
        .agent_commands
        .insert("opencode".into(), "opencode2 --port 0".into());
    let config = Config::with_profiles(vec![profile.clone()], Some(ProfileId::new("pwsh")));
    config.validate().expect("override válido");
    assert_eq!(
        profile.agent_command("opencode"),
        Some("opencode2 --port 0")
    );
    assert_eq!(profile.agent_command("codex"), None);

    let mut bad = profile.clone();
    bad.agent_commands.insert("codex".into(), "  ".into());
    let config = Config::with_profiles(vec![bad], Some(ProfileId::new("pwsh")));
    assert_eq!(
        field_of(config.validate().expect_err("vacío")),
        "profiles[0].agent_commands.codex"
    );

    let mut bad = profile;
    bad.agent_commands.insert("Con Espacio".into(), "x".into());
    let config = Config::with_profiles(vec![bad], Some(ProfileId::new("pwsh")));
    assert_eq!(
        field_of(config.validate().expect_err("clave")),
        "profiles[0].agent_commands.Con Espacio"
    );
}

#[test]
fn custom_agent_command_is_validated() {
    let mut config = Config::default();
    let mut aider = agent("aider");
    aider.command = Some("aider --model sonnet".into());
    config.agents.custom.push(aider.clone());
    config.validate().expect("comando válido");

    aider.command = Some(" ".into());
    config.agents.custom = vec![aider];
    assert_eq!(
        field_of(config.validate().expect_err("vacío")),
        "agents.custom[0].command"
    );
}

#[test]
fn agent_commands_round_trip_through_toml() {
    let source = r#"
schema_version = 1

[terminal]
default_profile = "ubuntu"

[[profiles]]
id = "ubuntu"
name = "Ubuntu"
command = "wsl.exe -d Ubuntu"

[profiles.agent_commands]
opencode = "opencode2"
"#;
    let config = parse_str(source, "test").expect("parsea");
    let profile = &config.profiles[0];
    assert_eq!(profile.agent_command("opencode"), Some("opencode2"));
    let written = toml::to_string(&config).expect("serializa");
    let again = parse_str(&written, "test").expect("reparsea");
    assert_eq!(again.profiles[0].agent_commands, profile.agent_commands);
}

fn rule(id: &str) -> crate::schema::FileRule {
    crate::schema::FileRule {
        id: id.into(),
        name: "Compose".into(),
        patterns: vec!["docker-compose*.yml".into()],
        actions: vec![crate::schema::FileAction {
            label: "Levantar".into(),
            command: "docker compose -f {path} up -d".into(),
            cwd: crate::schema::ActionCwd::Root,
            default: true,
        }],
    }
}

#[test]
fn file_rules_are_parsed_with_nested_actions() {
    let source = r#"
[files]
show_hidden = true
exclude = ["*.log"]

[[files.rules]]
id = "compose"
name = "Compose"
match = ["docker-compose*.yml", "compose.yaml"]

[[files.rules.actions]]
label = "Levantar"
command = "docker compose -f {path} up -d"
default = true

[[files.rules.actions]]
label = "Logs"
command = "docker compose -f {path} logs -f"
cwd = "file_dir"

[[profiles]]
id = "a"
name = "A"
command = "cmd"
"#;
    let config = parse_str(source, "config.toml").expect("válida");
    let files = &config.files;
    assert!(files.show_hidden);
    assert!(files.respect_gitignore && files.builtin_rules);
    assert_eq!(files.exclude, vec!["*.log"]);
    let rule = &files.rules[0];
    assert_eq!(rule.patterns.len(), 2);
    assert_eq!(rule.actions[1].cwd, crate::schema::ActionCwd::FileDir);
    assert_eq!(
        rule.default_action().map(|a| a.label.as_str()),
        Some("Levantar")
    );
}

#[test]
fn file_rules_are_validated_by_field() {
    let mut config = Config::default();
    config.files.rules = vec![rule("a"), rule("a")];
    assert_eq!(
        field_of(config.validate().expect_err("dup")),
        "files.rules[1].id"
    );

    let mut two_defaults = rule("a");
    two_defaults.actions.push(two_defaults.actions[0].clone());
    config.files.rules = vec![two_defaults];
    assert_eq!(
        field_of(config.validate().expect_err("dos default")),
        "files.rules[0].actions"
    );

    let mut multiline = rule("a");
    multiline.actions[0].command = "echo a\nrm -rf /".into();
    config.files.rules = vec![multiline];
    assert_eq!(
        field_of(config.validate().expect_err("multilínea")),
        "files.rules[0].actions[0].command"
    );

    let mut empty = rule("a");
    empty.patterns.clear();
    config.files.rules = vec![empty];
    assert_eq!(
        field_of(config.validate().expect_err("sin patrones")),
        "files.rules[0].match"
    );

    config.files.rules.clear();
    config.files.exclude = vec![String::new()];
    assert_eq!(
        field_of(config.validate().expect_err("vacío")),
        "files.exclude"
    );
}

#[test]
fn containers_are_validated_by_field() {
    let mut config = Config::default();
    config.containers.refresh_ms = 100;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "containers.refresh_ms"
    );

    let mut config = Config::default();
    config.containers.cli = r"C:\Program Files\Docker\docker.exe".into();
    assert_eq!(
        field_of(config.validate().expect_err("espacios")),
        "containers.cli"
    );

    let mut config = Config::default();
    config.containers.cli = "podman".into();
    config.containers.logs_tail = 0;
    config.validate().expect("válido");
}

#[test]
fn git_is_validated_by_field() {
    let mut config = Config::default();
    config.git.binary = r"C:\Program Files\Git\bin\git.exe".into();
    assert_eq!(
        field_of(config.validate().expect_err("espacios")),
        "git.binary"
    );

    let mut config = Config::default();
    config.git.refresh_ms = 10;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "git.refresh_ms"
    );

    let mut config = Config::default();
    config.git.pager = "delta\n--x".into();
    assert_eq!(
        field_of(config.validate().expect_err("control")),
        "git.pager"
    );

    let mut config = Config::default();
    config.git.pager = "delta --side-by-side".into();
    config.validate().expect("válido");
}

#[test]
fn ports_refresh_is_validated() {
    let mut config = Config::default();
    config.ports.refresh_ms = 100;
    assert_eq!(
        field_of(config.validate().expect_err("rango")),
        "ports.refresh_ms"
    );
    config.ports.refresh_ms = 60_000;
    config.validate().expect("válido");
}

#[test]
fn ssh_is_validated_by_field() {
    let mut config = Config::default();
    config.ssh.binary = " ".into();
    assert_eq!(
        field_of(config.validate().expect_err("vacío")),
        "ssh.binary"
    );
    config.ssh.binary = "ssh".into();
    config.ssh.exclude = vec!["a\nb".into()];
    assert_eq!(
        field_of(config.validate().expect_err("control")),
        "ssh.exclude"
    );
    config.ssh.exclude = vec!["host".into(); crate::MAX_SSH_EXCLUDES + 1];
    assert_eq!(
        field_of(config.validate().expect_err("demasiados")),
        "ssh.exclude"
    );
    config.ssh.exclude.clear();
    config.validate().expect("válido");
}

#[test]
fn ssh_profiles_are_validated_by_field() {
    let mut config = Config::default();
    config.upsert_profile(Profile::ssh(
        "prod",
        "Prod",
        crate::SshTarget::new("-oProxyCommand=x"),
        "ssh",
    ));
    assert_eq!(
        field_of(config.validate().expect_err("host")),
        "profiles[1].ssh.host"
    );
    config.upsert_profile(Profile::ssh(
        "prod",
        "Prod",
        crate::SshTarget::new("prod"),
        "ssh",
    ));
    config.validate().expect("válido");
    assert_eq!(config.unique_profile_id("Prod").as_str(), "prod-2");
    assert_eq!(config.unique_profile_id("Staging").as_str(), "staging");
}

#[test]
fn ssh_profile_with_a_command_is_rejected() {
    let source = "[[profiles]]\nid = \"a\"\nname = \"A\"\ncommand = \"ssh x\"\n\
                  [profiles.ssh]\nhost = \"x\"\n";
    let error = crate::parse_str(source, "prueba").expect_err("sobra command");
    assert_eq!(field_of(error), "profiles[0].command");
    let source = "[[profiles]]\nid = \"a\"\nname = \"A\"\n[profiles.ssh]\nhost = \"x\"\n";
    let config = crate::parse_str(source, "prueba").expect("válido");
    assert_eq!(config.profiles[0].command, "ssh -t x");
}
