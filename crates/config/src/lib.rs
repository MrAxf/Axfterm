//! Configuración de Axfterm: rutas, esquema TOML, perfiles y su
//! descubrimiento, escritura atómica y hot reload.
//!
//! El crate no conoce GPUI ni el terminal: expone datos y errores tipados.
//! Todas las funciones que tocan disco o procesos son bloqueantes y el
//! llamador las ejecuta fuera del hilo de UI.

mod error;
pub mod fs_util;
pub mod paths;
pub mod profiles;
pub mod schema;
pub mod watch;
mod write;

pub use error::ConfigError;
pub use fs_util::{backup_file, read_bounded, utc_stamp, write_atomic};
pub use paths::{CONFIG_DIR_ENV, Channel, ConfigPaths, PathError, config_dir, default_config_dir};
pub use profiles::{
    CommandError, CommandLine, DEFAULT_SSH_PORT, DetectedProfile, Discovery, DiscoveryHost,
    MAX_PROFILE_COMMAND_CHARS, MAX_PROFILE_NAME_CHARS, MAX_PROFILES, MAX_SSH_CONFIG_HOSTS,
    MAX_SSH_IDENTITY_CHARS, MAX_SSH_TARGET_CHARS, Platform, Profile, ProfileId, SSH_ICON, SshFs,
    SshTarget, SystemHost, SystemSshFs, check_host, check_identity, check_port, check_user,
    discover, discover_with, fallback_profile, parse_wsl_distros, ssh_config_hosts,
    ssh_config_hosts_with, ssh_host_from, tokenize, user_home, user_ssh_dir, wsl_distro_from,
    wsl_distros,
};
pub use schema::ranges;
pub use schema::{
    ActionCwd, AgentsConfig, CONFIG_SCHEMA_VERSION, Config, ContainersConfig, ControlConfig,
    CursorStyle, CustomAgent, FileAction, FileRule, FilesConfig, GitConfig, KeyChords,
    KeymapConfig, LoadedConfig, MAX_ACTION_COMMAND_CHARS, MAX_CONFIG_BYTES,
    MAX_CONTAINER_CLI_CHARS, MAX_CUSTOM_AGENTS, MAX_FILE_PATTERNS, MAX_FILE_RULES,
    MAX_FONT_FEATURES, MAX_GIT_BINARY_CHARS, MAX_GIT_PAGER_CHARS, MAX_KEYMAP_ENTRIES,
    MAX_PATTERN_CHARS, MAX_RULE_ACTIONS, MAX_SCROLLBACK_LINES, MAX_SSH_BINARY_CHARS,
    MAX_SSH_EXCLUDES, MAX_SSH_HOST_CHARS, PortsConfig, SshConfig, TerminalConfig, UiConfig,
    default_template, load, load_or_create, load_or_create_with, parse_font_feature, parse_str,
};
pub use watch::{ConfigWatcher, DEBOUNCE, WatchError, WatchEvent, watch};
pub use write::{
    append_profiles, read_config_text, upsert_profile, write_config, write_config_checked,
};
