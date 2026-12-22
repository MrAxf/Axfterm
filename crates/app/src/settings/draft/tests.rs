use super::*;

fn config() -> Config {
    Config::with_profiles(
        vec![
            Profile::new("pwsh", "PowerShell", "pwsh -NoLogo"),
            Profile::new("cmd", "Símbolo del sistema", "cmd /Q"),
        ],
        Some(ProfileId::new("pwsh")),
    )
}

fn draft() -> SettingsDraft {
    SettingsDraft::new(config(), Some("texto".into()))
}

fn profile_form(name: &str, command: &str) -> ProfileForm {
    ProfileForm {
        name: name.into(),
        command: command.into(),
        icon: None,
    }
}

#[test]
fn sections_cycle_in_both_directions() {
    assert_eq!(
        SettingsSection::Appearance.next(1),
        SettingsSection::Terminal
    );
    assert_eq!(SettingsSection::Appearance.next(-1), SettingsSection::Git);
    assert_eq!(SettingsSection::Agents.next(1), SettingsSection::Files);
    assert_eq!(SettingsSection::Files.next(1), SettingsSection::Containers);
    assert_eq!(SettingsSection::Containers.next(1), SettingsSection::Ports);
    assert_eq!(SettingsSection::Ports.next(1), SettingsSection::Git);
    assert_eq!(SettingsSection::Git.next(1), SettingsSection::Appearance);
}

#[test]
fn numeric_values_clamp_and_snap() {
    let mut draft = draft();
    draft.set_ui_font_size(30.0);
    assert_eq!(draft.config().ui.font_size, 24.0);
    draft.set_ui_scale(1.234);
    assert_eq!(draft.config().ui.scale, 1.25);
    draft.set_terminal_font_size(2.0);
    assert_eq!(draft.config().terminal.font_size, 8.0);
    draft.set_line_height(1.12);
    assert_eq!(draft.config().terminal.line_height, 1.1);
    draft.set_scrollback(12_345.0);
    assert_eq!(draft.config().terminal.scrollback_lines, 12_000);
    draft.set_scrollback(99_999.0);
    assert_eq!(draft.config().terminal.scrollback_lines, 50_000);
    draft.set_image_memory(100.0);
    assert_eq!(draft.config().terminal.image_memory_mb, 96);
    draft.set_image_memory(0.0);
    assert_eq!(draft.config().terminal.image_memory_mb, 16);
    draft.set_image_memory(5_000.0);
    assert_eq!(draft.config().terminal.image_memory_mb, 1024);
    draft.set_inline_images(false);
    assert!(!draft.config().terminal.inline_images);
    draft.set_link_paths(false);
    assert!(!draft.config().terminal.link_paths);
    draft.set_font_ligatures(false);
    assert!(!draft.config().terminal.font_ligatures);
    draft.set_link_require_ctrl(false);
    assert!(!draft.config().terminal.link_require_ctrl);
    draft.set_scan_interval(120.0);
    assert_eq!(draft.config().agents.scan_interval_ms, 500);
    draft.set_scan_interval(1_549.0);
    assert_eq!(draft.config().agents.scan_interval_ms, 1_500);
    assert!(draft.validate(), "{:?}", draft.errors);
}

#[test]
fn dirty_tracks_differences_with_the_base() {
    let mut draft = draft();
    assert!(!draft.is_dirty());
    draft.set_theme("Monokai");
    assert!(draft.is_dirty());
    draft.set_theme("One Dark");
    assert!(!draft.is_dirty());
}

#[test]
fn new_profiles_get_a_unique_slug() {
    let mut draft = draft();
    let id = draft
        .save_profile(None, &profile_form("PowerShell", "pwsh"))
        .expect("perfil válido");
    assert_eq!(id.as_str(), "powershell");
    let again = draft
        .save_profile(None, &profile_form("PowerShell", "pwsh"))
        .expect("perfil válido");
    assert_eq!(again.as_str(), "powershell-2");
    assert_eq!(slugify("Git Bash (MSYS)"), "git-bash-msys");
    assert_eq!(slugify("  ¡!  "), "perfil");
}

#[test]
fn invalid_profiles_are_rejected_without_touching_the_draft() {
    let mut draft = draft();
    let error = draft
        .save_profile(None, &profile_form("", "pwsh"))
        .expect_err("debe fallar");
    assert_eq!(error.field, Some(form::FormField::Name));
    assert!(
        draft
            .save_profile(None, &profile_form("Vacío", "  "))
            .is_err()
    );
    assert!(!draft.is_dirty());
}

#[test]
fn editing_a_profile_keeps_its_id_and_position() {
    let mut draft = draft();
    let id = ProfileId::new("cmd");
    let mut edited = profile_form("CMD", "cmd /K");
    edited.icon = Some("ui/terminal".into());
    draft.save_profile(Some(&id), &edited).expect("válido");
    let profile = &draft.config().profiles[1];
    assert_eq!(profile.id, id);
    assert_eq!(profile.command, "cmd /K");
    assert_eq!(profile.icon.as_deref(), Some("ui/terminal"));
}

#[test]
fn duplicate_move_and_delete_follow_the_rules() {
    let mut draft = draft();
    let pwsh = ProfileId::new("pwsh");
    let copy = draft.duplicate_profile(&pwsh).expect("duplica");
    assert_eq!(draft.config().profiles[1].id, copy);
    draft.move_item(ListKind::Profiles, copy.as_str(), 2);
    assert_eq!(draft.config().profiles[2].id, copy);
    draft.move_item(ListKind::Profiles, copy.as_str(), 3);
    assert_eq!(draft.config().profiles[2].id, copy, "no sale del final");

    assert!(draft.delete_profile(&pwsh).is_err(), "es el predeterminado");
    draft.set_default_profile(&copy);
    draft
        .delete_profile(&pwsh)
        .expect("ya no es el predeterminado");
    draft.delete_profile(&ProfileId::new("cmd")).expect("borra");
    assert!(draft.delete_profile(&copy).is_err(), "es el último");
    assert!(draft.validate(), "{:?}", draft.errors);
}

#[test]
fn default_profile_must_exist() {
    let mut draft = draft();
    draft.set_default_profile(&ProfileId::new("nope"));
    assert_eq!(draft.config().terminal.default_profile.as_str(), "pwsh");
}

#[test]
fn rebinding_replaces_the_shortcut_and_resets_cleanly() {
    let mut draft = draft();
    draft.set_binding("tab.new", "Ctrl-Alt-N").expect("válido");
    assert_eq!(draft.keymap().chords_for("tab.new"), vec!["ctrl-alt-n"]);
    assert!(draft.is_custom_binding("tab.new"));
    draft.reset_action("tab.new");
    assert!(!draft.is_custom_binding("tab.new"));
    assert!(!draft.is_dirty());
}

#[test]
fn choosing_the_default_shortcut_leaves_no_override() {
    let mut draft = draft();
    draft.unbind_action("tab.new");
    draft
        .set_binding("tab.new", "ctrl-shift-t")
        .expect("válido");
    assert!(!draft.is_custom_binding("tab.new"));
    assert!(!draft.is_dirty());
}

#[test]
fn a_shortcut_of_another_action_is_explained() {
    let mut draft = draft();
    let error = draft
        .set_binding("tab.new", "ctrl-shift-w")
        .expect_err("debe fallar");
    assert!(error.message.contains("Cerrar terminal"), "{error:?}");
    assert_eq!(error.taken.as_deref(), Some("ctrl-shift-w"));
    assert!(!draft.is_dirty());
}

#[test]
fn reassigning_only_takes_that_shortcut() {
    let mut draft = draft();
    // «Siguiente terminal» tiene dos: conserva el otro.
    draft.reassign("tab.new", "ctrl-tab").expect("reasigna");
    let keymap = draft.keymap();
    assert_eq!(keymap.chords_for("tab.new"), vec!["ctrl-tab"]);
    assert_eq!(keymap.chords_for("tab.next"), vec!["ctrl-pagedown"]);
    assert!(draft.validate(), "{:?}", draft.errors);

    draft
        .reassign("tab.rename", "ctrl-shift-w")
        .expect("reasigna");
    assert!(draft.keymap().chords_for("tab.close").is_empty());
    assert!(draft.validate(), "{:?}", draft.errors);
}

#[test]
fn terminal_keys_are_rejected() {
    let mut draft = draft();
    for chord in ["ctrl-c", "ctrl-d", "ctrl-z", "a", "shift-x"] {
        assert!(draft.set_binding("tab.new", chord).is_err(), "{chord}");
    }
}

#[test]
fn unbinding_leaves_the_action_without_shortcut() {
    let mut draft = draft();
    draft.unbind_action("tab.new");
    assert!(draft.keymap().chords_for("tab.new").is_empty());
    assert!(draft.validate(), "{:?}", draft.errors);
}

#[test]
fn restore_defaults_keeps_profiles() {
    let mut draft = draft();
    draft.set_ui_font_size(20.0);
    draft.set_default_profile(&ProfileId::new("cmd"));
    draft.unbind_action("tab.new");
    draft.restore_defaults();
    let config = draft.config();
    assert_eq!(config.ui.font_size, 14.0);
    assert!(config.keymap.unbind.is_empty());
    assert_eq!(config.profiles.len(), 2);
    assert_eq!(config.terminal.default_profile.as_str(), "cmd");
}

#[test]
fn own_write_is_ignored() {
    let mut draft = draft();
    draft.set_theme("Monokai");
    draft.commit_saved("escrito".into());
    assert!(!draft.is_dirty());
    let parsed = Some(draft.config().clone());
    assert_eq!(
        draft.external_change(Some("escrito"), parsed),
        ExternalOutcome::Ignored
    );
}

#[test]
fn external_change_reloads_a_clean_draft() {
    let mut draft = draft();
    let mut external = config();
    external.ui.theme = "Cobalt2".into();
    let outcome = draft.external_change(Some("nuevo"), Some(external));
    assert_eq!(outcome, ExternalOutcome::Reloaded);
    assert_eq!(draft.config().ui.theme, "Cobalt2");
    assert_eq!(draft.baseline(), Some("nuevo"));
    assert!(!draft.is_dirty());
}

#[test]
fn external_change_conflicts_with_a_dirty_draft() {
    let mut draft = draft();
    draft.set_ui_font_size(16.0);
    let mut external = config();
    external.ui.theme = "Cobalt2".into();
    let outcome = draft.external_change(Some("nuevo"), Some(external));
    assert_eq!(outcome, ExternalOutcome::Conflict);
    assert_eq!(draft.config().ui.font_size, 16.0, "conserva el borrador");

    let mut keep = draft.clone();
    keep.keep_editing();
    assert!(keep.conflict.is_none());
    assert_eq!(keep.baseline(), Some("texto"), "guardar volverá a chocar");

    let mut overwrite = draft.clone();
    overwrite.allow_overwrite();
    assert!(overwrite.overwrite);

    draft.reload_external();
    assert_eq!(draft.config().ui.theme, "Cobalt2");
    assert_eq!(draft.config().ui.font_size, 14.0);
    assert!(!draft.is_dirty());
}

#[test]
fn invalid_external_file_keeps_the_draft() {
    let mut draft = draft();
    draft.set_ui_font_size(16.0);
    assert_eq!(
        draft.external_change(Some("roto"), None),
        ExternalOutcome::Invalid
    );
    assert_eq!(draft.config().ui.font_size, 16.0);
    assert!(draft.notice.is_some());
}

#[test]
fn edits_survive_a_write_and_reload() {
    let dir = std::env::temp_dir().join(format!(
        "axf-settings-e2e-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).expect("crea dir temporal");
    let path = dir.join("config.toml");
    let source = "# mis ajustes\nschema_version = 1\n\n[ui]\n# tema\ntheme = \"One Dark\"\n\n\
                  [terminal]\ndefault_profile = \"pwsh\"\n\n[[profiles]]\n# principal\n\
                  id = \"pwsh\"\nname = \"PowerShell\"\ncommand = \"pwsh -NoLogo\"\n";
    std::fs::write(&path, source).expect("escribe base");
    let base = axf_config::parse_str(source, "base").expect("base válida");
    let mut draft = SettingsDraft::new(base, Some(source.into()));

    draft.set_theme("Monokai");
    draft.set_ui_font_size(16.0);
    draft.set_terminal_font(Some("Cascadia Mono".into()));
    draft.set_line_height(1.2);
    draft.set_cursor_blink(false);
    draft.set_agents_enabled(false);
    draft.set_scan_interval(2_000.0);
    let cmd = draft
        .save_profile(None, &profile_form("CMD", "cmd /Q"))
        .expect("perfil válido");
    draft.set_default_profile(&cmd);
    draft.set_binding("tab.new", "ctrl-alt-n").expect("atajo");
    draft.unbind_action("app.quit");
    assert!(draft.validate(), "{:?}", draft.errors);

    let written = axf_config::write_config_checked(
        &path,
        draft.baseline().unwrap_or_default(),
        draft.base(),
        draft.config(),
    )
    .expect("escribe");
    assert!(written.contains("# mis ajustes"));
    assert!(written.contains("# principal"));
    let reloaded = axf_config::parse_str(&written, "escrito").expect("recarga");
    assert_eq!(&reloaded, draft.config());
    draft.commit_saved(written.clone());
    assert_eq!(
        draft.external_change(Some(&written), Some(reloaded)),
        ExternalOutcome::Ignored
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ssh_profiles_are_added_and_replaced_by_id() {
    let mut draft = draft();
    let target = axf_config::SshTarget::new("prod");
    let profile = axf_config::Profile::ssh("prod", "Prod", target, "ssh");
    let id = draft.upsert_profile(profile.clone()).expect("añade");
    assert_eq!(draft.config().profile(&id), Some(&profile));
    let mut renamed = profile;
    renamed.name = "Producción".into();
    draft.upsert_profile(renamed).expect("reemplaza");
    let count = draft
        .config()
        .profiles
        .iter()
        .filter(|profile| profile.id == id)
        .count();
    assert_eq!(count, 1);
    assert_eq!(
        draft
            .config()
            .profile(&id)
            .map(|profile| profile.name.as_str()),
        Some("Producción")
    );
    let bad = axf_config::Profile::ssh("bad", "Bad", axf_config::SshTarget::new("a b"), "ssh");
    assert!(draft.upsert_profile(bad).is_err());
}
