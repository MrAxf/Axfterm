//! Esquema de `config.toml` (versión 1).
//!
//! El archivo es la interfaz de configuración: se edita a mano y se recarga en
//! caliente. Los campos desconocidos son un error para que un typo no se
//! ignore en silencio, y los rangos se validan sin recortes silenciosos.

mod containers;
mod control;
mod files;
mod font_features;
mod git;
mod keymap;
mod load;
mod ports;
pub mod ranges;
mod ssh;
mod template;
mod validate;

pub use containers::{ContainersConfig, MAX_CONTAINER_CLI_CHARS};
pub use control::ControlConfig;
pub use files::{
    ActionCwd, FileAction, FileRule, FilesConfig, MAX_ACTION_COMMAND_CHARS, MAX_FILE_PATTERNS,
    MAX_FILE_RULES, MAX_PATTERN_CHARS, MAX_RULE_ACTIONS,
};
pub use font_features::{MAX_FONT_FEATURES, parse_font_feature};
pub use git::{GitConfig, MAX_GIT_BINARY_CHARS, MAX_GIT_PAGER_CHARS};
pub use keymap::{KeyChords, KeymapConfig, MAX_KEYMAP_ENTRIES};
pub(crate) use load::read_source;
pub use load::{LoadedConfig, load, load_or_create, load_or_create_with, parse_str};
pub use ports::PortsConfig;
pub use ssh::{MAX_SSH_BINARY_CHARS, MAX_SSH_EXCLUDES, MAX_SSH_HOST_CHARS, SshConfig};
pub use template::default_template;

use crate::profiles::{Profile, ProfileId, fallback_profile};
use serde::{Deserialize, Serialize};

/// Versión de esquema que entiende esta build.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;
/// Tamaño máximo de `config.toml`.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
/// Líneas de scrollback configurables por terminal.
pub const MAX_SCROLLBACK_LINES: u32 = 50_000;
/// Máximo de agentes definidos por el usuario.
pub const MAX_CUSTOM_AGENTS: usize = 32;

/// Configuración completa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Versión del esquema (`schema_version = 1`).
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    /// Interfaz.
    #[serde(default)]
    pub ui: UiConfig,
    /// Terminal.
    #[serde(default)]
    pub terminal: TerminalConfig,
    /// Perfiles de terminal en orden de menú (`[[profiles]]`).
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Detección de agentes.
    #[serde(default)]
    pub agents: AgentsConfig,
    /// Atajos de teclado.
    #[serde(default)]
    pub keymap: KeymapConfig,
    /// Explorador de archivos y reglas de apertura.
    #[serde(default)]
    pub files: FilesConfig,
    /// Contenedores del panel derecho.
    #[serde(default)]
    pub containers: ContainersConfig,
    /// Puertos en escucha del panel derecho.
    #[serde(default)]
    pub ports: PortsConfig,
    /// Control desde las propias terminales (`axf`).
    #[serde(default)]
    pub control: ControlConfig,
    /// Git del panel derecho, explorador y sidebar.
    #[serde(default)]
    pub git: GitConfig,
    /// `ssh` del sistema para los perfiles SSH e importación de
    /// `~/.ssh/config`.
    #[serde(default)]
    pub ssh: SshConfig,
}

fn schema_version() -> u32 {
    CONFIG_SCHEMA_VERSION
}

impl Default for Config {
    /// Configuración mínima válida con el perfil de respaldo de la plataforma.
    fn default() -> Self {
        Self::with_profiles(vec![fallback_profile()], None)
    }
}

impl Config {
    /// Configuración por defecto con unos perfiles dados. `default_profile`
    /// cae en el primero si es `None`.
    pub fn with_profiles(profiles: Vec<Profile>, default_profile: Option<ProfileId>) -> Self {
        let default_profile = default_profile
            .or_else(|| profiles.first().map(|profile| profile.id.clone()))
            .unwrap_or_default();
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            ui: UiConfig::default(),
            terminal: TerminalConfig {
                default_profile,
                ..TerminalConfig::default()
            },
            profiles,
            agents: AgentsConfig::default(),
            keymap: KeymapConfig::default(),
            files: FilesConfig::default(),
            containers: ContainersConfig::default(),
            ports: PortsConfig::default(),
            control: ControlConfig::default(),
            git: GitConfig::default(),
            ssh: SshConfig::default(),
        }
    }

    /// Perfil por id.
    pub fn profile(&self, id: &ProfileId) -> Option<&Profile> {
        self.profiles.iter().find(|profile| &profile.id == id)
    }

    /// Perfil por defecto (siempre existe en una config validada).
    pub fn default_profile(&self) -> Option<&Profile> {
        self.profile(&self.terminal.default_profile)
    }

    /// Recalcula el `command` de los perfiles SSH con `[ssh] binary`.
    pub fn derive_ssh_commands(&mut self) {
        let binary = self.ssh.binary.clone();
        for profile in &mut self.profiles {
            profile.derive_command(&binary);
        }
    }

    /// Id libre para un perfil llamado `name`: su slug, o `slug-2`,
    /// `slug-3`… si ya existe.
    pub fn unique_profile_id(&self, name: &str) -> ProfileId {
        let base = crate::profiles::slugify(name);
        let taken = |candidate: &str| {
            self.profiles
                .iter()
                .any(|profile| profile.id.as_str() == candidate)
        };
        if !taken(&base) {
            return ProfileId::new(base);
        }
        (2..)
            .map(|index| format!("{base}-{index}"))
            .find(|candidate| !taken(candidate))
            .map(ProfileId::new)
            .unwrap_or_default()
    }

    /// Añade `profile` o sustituye al que tiene su id, con `command`
    /// derivado si es SSH.
    pub fn upsert_profile(&mut self, mut profile: Profile) {
        profile.derive_command(&self.ssh.binary);
        match self
            .profiles
            .iter_mut()
            .find(|existing| existing.id == profile.id)
        {
            Some(existing) => *existing = profile,
            None => self.profiles.push(profile),
        }
    }
}

/// `[ui]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// Tema activo por nombre (built-in o archivo de `themes/`).
    pub theme: String,
    /// Familia de la UI; `None` usa la cadena recomendada de la plataforma.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Tamaño base de la UI en píxeles lógicos (11–24). Todo tamaño de la UI
    /// se deriva de él.
    pub font_size: f32,
    /// Escala global de la UI (0.8–2.0), aparte del DPI del monitor.
    pub scale: f32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "One Dark".into(),
            font_family: None,
            font_size: 14.0,
            scale: 1.0,
        }
    }
}

/// Forma del cursor del terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    /// Bloque.
    #[default]
    Block,
    /// Barra vertical.
    Bar,
    /// Subrayado.
    Underline,
}

impl CursorStyle {
    /// Valor textual en `config.toml`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Bar => "bar",
            Self::Underline => "underline",
        }
    }
}

/// `[terminal]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalConfig {
    /// Perfil de las pestañas nuevas; si falta, el primero de `[[profiles]]`.
    pub default_profile: ProfileId,
    /// Familia monoespaciada; `None` usa la cadena recomendada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Tamaño de fuente del terminal (8–32).
    pub font_size: f32,
    /// Ligaduras de la fuente (`liga`, `clig`, `calt`).
    pub font_ligatures: bool,
    /// Features OpenType extra (`"ss01"`, `"cv05=2"`, `"-calt"`); mandan
    /// sobre `font_ligatures` si repiten etiqueta.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_features: Vec<String>,
    /// Multiplicador de altura de línea (1.0–2.5).
    pub line_height: f32,
    /// Líneas de historial por terminal (0–50000).
    pub scrollback_lines: u32,
    /// Forma del cursor.
    pub cursor_style: CursorStyle,
    /// Parpadeo del cursor.
    pub cursor_blink: bool,
    /// Guardar el historial de cada terminal al cerrar la app y restaurarlo
    /// (junto con el texto sin enviar) al reabrirla.
    pub restore_history: bool,
    /// Imágenes en línea: kitty graphics y Sixel.
    pub inline_images: bool,
    /// Memoria máxima de imágenes por terminal, en MiB (16–1024).
    pub image_memory_mb: u32,
    /// Detectar rutas clicables además de URLs.
    pub link_paths: bool,
    /// Hace falta `Ctrl` para resaltar y abrir enlaces con el ratón.
    pub link_require_ctrl: bool,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            default_profile: ProfileId::default(),
            font_family: None,
            font_size: 13.0,
            font_ligatures: true,
            font_features: Vec::new(),
            line_height: 1.0,
            scrollback_lines: 10_000,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
            restore_history: true,
            inline_images: true,
            image_memory_mb: 128,
            link_paths: true,
            link_require_ctrl: true,
        }
    }
}

/// `[agents]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsConfig {
    /// Detección activa.
    pub enabled: bool,
    /// Intervalo del escaneo de procesos en milisegundos (500–5000).
    pub scan_interval_ms: u64,
    /// Avisar cuando un agente necesita al usuario.
    pub notify_on_attention: bool,
    /// Mostrar la cuota de la suscripción en los botones de agente cuando el
    /// CLI la deja escrita en disco (sin red).
    pub show_quota: bool,
    /// Reabrir al arrancar los agentes que estaban abiertos al cerrar, en su
    /// misma sesión cuando se puede averiguar.
    pub resume_on_restore: bool,
    /// Pedir a las TUIs de agente su modo a pantalla completa (Claude Code:
    /// `CLAUDE_CODE_NO_FLICKER=1` en el shell de cada pestaña).
    pub fullscreen_tui: bool,
    /// Agentes definidos por el usuario (`[[agents.custom]]`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<CustomAgent>,
}

impl Default for AgentsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scan_interval_ms: 1500,
            notify_on_attention: true,
            show_quota: true,
            resume_on_restore: true,
            fullscreen_tui: true,
            custom: Vec::new(),
        }
    }
}

/// Agente definido por el usuario (`[[agents.custom]]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomAgent {
    /// Id estable (slug).
    pub id: String,
    /// Nombre visible.
    pub label: String,
    /// Nombres de ejecutable que lo identifican (`aider`, `aider.exe`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binaries: Vec<String>,
    /// Fragmentos del argv que lo identifican cuando corre bajo un intérprete
    /// (`node .../my-agent/cli.js`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_markers: Vec<String>,
    /// Icono: id de catálogo o ruta a una imagen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Comando que lo lanza (`aider --model x`). Sin él se usa el primer
    /// ejecutable de `binaries`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Argumentos que reanudan la última sesión (`--continue`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resume_args: Vec<String>,
    /// Argumentos que reanudan una sesión concreta; `{id}` se sustituye por
    /// el id de la sesión (`--resume {id}`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resume_session_args: Vec<String>,
}
