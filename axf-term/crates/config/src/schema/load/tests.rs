use super::*;
use crate::fs_util::test_dir;
use crate::profiles::{DetectedProfile, Profile};

const MINIMAL: &str = r#"schema_version = 1

[[profiles]]
id = "a"
name = "A"
command = "cmd.exe"
"#;

fn fake_discovery() -> Discovery {
    Discovery {
        profiles: vec![
            DetectedProfile {
                profile: Profile::new("cmd", "Símbolo del sistema", "cmd.exe"),
                executable: None,
            },
            DetectedProfile {
                profile: Profile::new("pwsh", "PowerShell 7", "pwsh.exe -NoLogo")
                    .with_icon("brand/powershell"),
                executable: None,
            },
        ],
    }
}

fn backups(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .expect("lee dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
        .count()
}

#[test]
fn missing_default_profile_uses_the_first() {
    let config = parse_str(MINIMAL, "config.toml").expect("válida");
    assert_eq!(config.terminal.default_profile.as_str(), "a");
    assert_eq!(config.ui.theme, "One Dark");
}

#[test]
fn unknown_fields_are_rejected_with_location() {
    let source = "schema_version = 1\n[ui]\nfont_sise = 14.0\n";
    match parse_str(source, "config.toml").expect_err("typo") {
        ConfigError::Parse { line, column, .. } => {
            assert_eq!(line, 3);
            assert!(column >= 1);
        }
        other => panic!("error inesperado: {other}"),
    }
    let source = format!("{MINIMAL}icon_path = \"x\"\n");
    assert!(matches!(
        parse_str(&source, "config.toml"),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn future_version_is_rejected_before_the_shape() {
    let source = "schema_version = 7\nnuevo_campo = true\n";
    assert!(matches!(
        parse_str(source, "config.toml"),
        Err(ConfigError::FutureVersion { found: 7, max: 1 })
    ));
}

#[test]
fn first_run_writes_the_template_once() {
    let dir = test_dir("first-run");
    let path = dir.join("config.toml");
    let loaded = load_or_create_with(&path, fake_discovery);
    assert!(loaded.created && loaded.warning.is_none());
    assert_eq!(loaded.config.terminal.default_profile.as_str(), "pwsh");
    let written = std::fs::read_to_string(&path).expect("plantilla escrita");
    assert!(written.starts_with("# Axfterm"));

    let again = load_or_create_with(&path, || panic!("no se redescubre"));
    assert!(again.from_file && !again.created);
    assert_eq!(again.config, loaded.config);
    assert_eq!(std::fs::read_to_string(&path).expect("lee"), written);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn future_schema_is_not_touched() {
    let dir = test_dir("future");
    let path = dir.join("config.toml");
    std::fs::write(&path, "schema_version = 9\n").expect("escribe");
    let loaded = load_or_create_with(&path, fake_discovery);
    assert!(loaded.warning.is_some());
    assert!(!loaded.from_file);
    assert_eq!(
        std::fs::read_to_string(&path).expect("lee"),
        "schema_version = 9\n"
    );
    assert_eq!(backups(&dir), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn corrupt_file_is_backed_up_and_defaults_are_used() {
    let dir = test_dir("corrupt");
    let path = dir.join("config.toml");
    std::fs::write(&path, "esto no es toml = =").expect("escribe");
    let loaded = load_or_create_with(&path, fake_discovery);
    assert!(loaded.warning.is_some());
    assert!(!path.exists());
    assert_eq!(backups(&dir), 1);
    assert_eq!(loaded.config.profiles.len(), 2);
    assert_eq!(loaded.config.terminal.default_profile.as_str(), "pwsh");
    loaded.config.validate().expect("defaults válidos");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn invalid_values_are_backed_up_too() {
    let dir = test_dir("invalid");
    let path = dir.join("config.toml");
    std::fs::write(&path, format!("{MINIMAL}\n[ui]\nfont_size = 99.0\n")).expect("escribe");
    let loaded = load_or_create_with(&path, fake_discovery);
    assert!(
        loaded
            .warning
            .as_deref()
            .is_some_and(|warning| warning.contains("ui.font_size"))
    );
    assert_eq!(backups(&dir), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn load_is_side_effect_free() {
    let dir = test_dir("load");
    let path = dir.join("config.toml");
    assert!(load(&path).expect("ausente").is_none());
    std::fs::write(&path, "[ui]\nfont_size = 99.0\n").expect("escribe");
    assert!(load(&path).is_err());
    assert!(path.exists(), "el hot reload no aparta el archivo");
    std::fs::write(&path, MINIMAL).expect("escribe");
    assert!(load(&path).expect("válida").is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn oversized_files_are_rejected() {
    let dir = test_dir("large");
    let path = dir.join("config.toml");
    let padding = "#".repeat(usize::try_from(MAX_CONFIG_BYTES).expect("cabe") + 1);
    std::fs::write(&path, padding).expect("escribe");
    assert!(matches!(load(&path), Err(ConfigError::TooLarge { .. })));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn line_column_is_char_aware() {
    assert_eq!(line_column("a\nñb", 4), (2, 2));
    assert_eq!(line_column("ñ", 1), (1, 1));
}
