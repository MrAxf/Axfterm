use super::*;
use crate::title::{TitleMatch, TitleSignal};

fn ids(registry: &AgentRegistry) -> Vec<&str> {
    registry
        .specs()
        .iter()
        .map(|spec| spec.id.as_str())
        .collect()
}

fn spec<'r>(registry: &'r AgentRegistry, id: &str) -> &'r AgentSpec {
    match registry.get(&AgentKind::new(id)) {
        Some(spec) => spec,
        None => panic!("agente {id}"),
    }
}

#[test]
fn builtins_are_listed_in_ui_order() {
    let registry = AgentRegistry::default();
    assert_eq!(
        ids(&registry),
        vec![
            "opencode",
            "copilot",
            "claude-code",
            "agy",
            "gemini",
            "codex"
        ]
    );
    for spec in registry.specs() {
        assert!(!spec.label.is_empty());
        assert!(spec.icon.starts_with("brand/"), "{}", spec.id);
        assert!(!spec.binaries.is_empty(), "{}", spec.id);
        assert!(!spec.command.is_empty());
    }
}

#[test]
fn lookup_accepts_ids_binaries_and_app_aliases() {
    let registry = AgentRegistry::default();
    let id = |name: &str| registry.lookup(name).map(|spec| spec.id.as_str());
    assert_eq!(id("opencode2"), Some("opencode"));
    assert_eq!(id("opencode-ai"), Some("opencode"));
    assert_eq!(id(" Copilot "), Some("copilot"));
    assert_eq!(id("github-copilot"), Some("copilot"));
    assert_eq!(id("claude"), Some("claude-code"));
    assert_eq!(id("claude-code"), Some("claude-code"));
    assert_eq!(id("antigravity"), Some("agy"));
    assert_eq!(id("gemini-cli"), Some("gemini"));
    assert_eq!(id("codex"), Some("codex"));
    assert_eq!(id("make"), None);
    assert_eq!(id(""), None);
}

#[test]
fn session_id_formats_reject_foreign_values() {
    let opencode = SessionIdFormat::OpenCodeSes;
    assert!(opencode.accepts("ses_dedee5759ffe9Dkg5yMdr6d3xb"));
    assert!(!opencode.accepts("opencode"));
    assert!(!opencode.accepts("ses_0000000000000000"));
    let uuid = SessionIdFormat::Uuid;
    assert!(uuid.accepts("0cb916db-26aa-40f2-86b5-1ba81b225fd2"));
    assert!(!uuid.accepts("0cb916db-26aa-40f2-86b5-1ba81b225fdz"));
    assert!(!uuid.accepts("opencode"));
    assert!(!SessionIdFormat::None.accepts("0cb916db-26aa-40f2-86b5-1ba81b225fd2"));
}

#[test]
fn resume_commands_come_from_the_table() {
    let registry = AgentRegistry::default();
    let uuid = "0cb916db-26aa-40f2-86b5-1ba81b225fd2";
    let opencode = spec(&registry, "opencode");
    assert_eq!(
        opencode.resume_command(None, None).as_deref(),
        Some("opencode --continue")
    );
    assert_eq!(
        opencode
            .resume_command(Some("  bun x opencode  "), None)
            .as_deref(),
        Some("bun x opencode --continue")
    );
    assert_eq!(
        opencode
            .resume_command(Some("opencode2"), Some("ses_dedee5759ffe9Dkg5yMdr6d3xb"))
            .as_deref(),
        Some("opencode2 --session ses_dedee5759ffe9Dkg5yMdr6d3xb")
    );
    // Un id inválido cae en `--continue`.
    assert_eq!(
        opencode.resume_command(None, Some("opencode")).as_deref(),
        Some("opencode --continue")
    );
    assert_eq!(
        spec(&registry, "copilot").resume_command(None, Some(uuid)),
        Some(format!("copilot --resume={uuid}"))
    );
    assert_eq!(
        spec(&registry, "claude-code").resume_command(None, Some(uuid)),
        Some(format!("claude --resume {uuid}"))
    );
    assert_eq!(
        spec(&registry, "codex")
            .resume_command(None, None)
            .as_deref(),
        Some("codex resume --last")
    );
    assert_eq!(spec(&registry, "agy").resume_command(None, None), None);
    assert_eq!(
        spec(&registry, "gemini").resume_command(None, Some(uuid)),
        None
    );
    assert_eq!(
        spec(&registry, "gemini").launch_command(Some(" ")),
        "gemini"
    );
}

#[test]
fn custom_specs_are_normalized_and_appended() {
    let registry = AgentRegistry::new(vec![
        CustomAgentSpec {
            id: " Aider ".into(),
            binaries: vec!["Aider.EXE".into()],
            script_markers: vec![r"Site-Packages\Aider".into()],
            resume_args: vec!["--restore-chat-history".into()],
            title_hints: vec![TitleRule::new(
                TitleMatch::Prefix("aider*".into()),
                TitleSignal::Working,
            )],
            ..CustomAgentSpec::default()
        },
        CustomAgentSpec {
            id: "   ".into(),
            binaries: vec!["ghost".into()],
            ..CustomAgentSpec::default()
        },
    ]);
    assert_eq!(ids(&registry).last(), Some(&"aider"));
    assert_eq!(registry.specs().len(), 7, "el id vacío se ignora");
    let aider = spec(&registry, "aider");
    assert_eq!(aider.label, "aider");
    assert_eq!(aider.icon, DEFAULT_AGENT_ICON);
    assert_eq!(aider.command, "aider");
    assert_eq!(aider.binaries, vec!["aider"]);
    assert_eq!(aider.script_markers, vec!["site-packages/aider"]);
    assert_eq!(
        aider.resume_command(None, None).as_deref(),
        Some("aider --restore-chat-history")
    );
    assert_eq!(
        registry.lookup("AIDER").map(|spec| spec.id.as_str()),
        Some("aider")
    );
}

#[test]
fn custom_specs_override_builtins_in_place() {
    let registry = AgentRegistry::new(vec![CustomAgentSpec {
        id: "claude-code".into(),
        label: Some("Claude (corp)".into()),
        icon: Some("brand/claude".into()),
        command: Some("claude-corp".into()),
        binaries: vec!["claude-corp".into()],
        ..CustomAgentSpec::default()
    }]);
    assert_eq!(registry.specs().len(), 6);
    assert_eq!(ids(&registry)[2], "claude-code");
    let claude = spec(&registry, "claude-code");
    assert_eq!(claude.label, "Claude (corp)");
    assert_eq!(claude.launch_command(None), "claude-corp");
    assert!(
        claude.title_hints.is_empty(),
        "el override reemplaza la fila"
    );
    assert_eq!(registry.lookup("claude"), None);
}

#[test]
fn gemini_is_detected_but_not_offered_for_launch() {
    let registry = AgentRegistry::default();
    assert!(!spec(&registry, "gemini").launchable);
    for id in ["opencode", "copilot", "claude-code", "agy", "codex"] {
        assert!(spec(&registry, id).launchable, "{id} debe poder abrirse");
    }
    let custom = AgentRegistry::new(vec![CustomAgentSpec {
        id: "aider".into(),
        ..CustomAgentSpec::default()
    }]);
    assert!(spec(&custom, "aider").launchable);
}

#[test]
fn session_ids_are_read_from_argv() {
    let registry = AgentRegistry::default();
    let argv = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    let uuid = "0f8b7c1e-2a1d-4c55-9a8e-1b2c3d4e5f60";
    let claude = spec(&registry, "claude-code");
    assert_eq!(
        claude.session_from_argv(&argv(&["claude", "--model", "x", "--resume", uuid])),
        Some(uuid.to_owned())
    );
    assert_eq!(
        claude.session_from_argv(&argv(&["claude", "--resume"])),
        None
    );
    assert_eq!(
        claude.session_from_argv(&argv(&["claude", "--resume", "no-es-uuid"])),
        None
    );
    let copilot = spec(&registry, "copilot");
    assert_eq!(
        copilot.session_from_argv(&argv(&["copilot", &format!("--resume={uuid}")])),
        Some(uuid.to_owned())
    );
    let codex = spec(&registry, "codex");
    assert_eq!(
        codex.session_from_argv(&argv(&["codex", "resume", uuid])),
        Some(uuid.to_owned())
    );
    assert_eq!(
        spec(&registry, "agy").session_from_argv(&argv(&["agy"])),
        None
    );
}

#[test]
fn token_format_accepts_simple_ids_only() {
    assert!(SessionIdFormat::Token.accepts("chat-2024.01_a"));
    assert!(!SessionIdFormat::Token.accepts("con espacio"));
    assert!(!SessionIdFormat::Token.accepts(""));
}

#[test]
fn tab_env_forces_claude_fullscreen_and_custom_override_drops_it() {
    let registry = AgentRegistry::default();
    assert_eq!(
        registry.tab_env(),
        vec![("CLAUDE_CODE_NO_FLICKER".to_owned(), "1".to_owned())]
    );
    let custom = AgentRegistry::new(vec![CustomAgentSpec {
        id: "claude-code".into(),
        ..CustomAgentSpec::default()
    }]);
    assert!(custom.tab_env().is_empty());
}
