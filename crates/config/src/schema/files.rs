//! `[files]`: explorador de archivos y reglas de apertura por tipo.
//!
//! ```toml
//! [files]
//! show_hidden = false
//! respect_gitignore = true
//! builtin_rules = true
//! exclude = ["*.log"]
//!
//! [[files.rules]]
//! id = "compose-prod"
//! name = "Docker Compose (prod)"
//! match = ["docker-compose.prod.yml"]
//!
//! [[files.rules.actions]]
//! label = "Levantar"
//! command = "docker compose -f {path} up -d"
//! default = true
//! ```
//!
//! Este crate solo comprueba la forma; el emparejado de patrones y la
//! expansión de marcadores viven en `axf_files`.

use serde::{Deserialize, Serialize};

/// Máximo de reglas de apertura definidas por el usuario.
pub const MAX_FILE_RULES: usize = 64;
/// Máximo de acciones por regla.
pub const MAX_RULE_ACTIONS: usize = 16;
/// Máximo de patrones por regla y de entradas de `exclude`.
pub const MAX_FILE_PATTERNS: usize = 64;
/// Longitud máxima de un patrón.
pub const MAX_PATTERN_CHARS: usize = 256;
/// Longitud máxima del comando de una acción.
pub const MAX_ACTION_COMMAND_CHARS: usize = 1024;

/// `[files]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FilesConfig {
    /// Mostrar archivos y carpetas ocultos (los que empiezan por `.`).
    pub show_hidden: bool,
    /// Ocultar lo que ignora `.gitignore` (solo proyectos locales).
    pub respect_gitignore: bool,
    /// Activar las reglas integradas (Docker, Compose, Cargo, npm…). Las
    /// reglas del usuario siempre tienen prioridad.
    pub builtin_rules: bool,
    /// Patrones de nombres que nunca se muestran (`*.log`, `node_modules`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Reglas de apertura del usuario (`[[files.rules]]`), en orden de
    /// prioridad.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<FileRule>,
    /// Editor para las rutas clicables de la terminal, con `{path}`, `{line}`
    /// y `{column}` (`code -g {path}:{line}:{column}`). Sin editor, se abren
    /// con la aplicación del sistema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<String>,
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self {
            show_hidden: false,
            respect_gitignore: true,
            builtin_rules: true,
            exclude: Vec::new(),
            rules: Vec::new(),
            editor: None,
        }
    }
}

/// Regla de apertura: qué archivos abarca y qué comandos ofrece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRule {
    /// Id estable (slug).
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Patrones con `*` y `?`, sin distinguir mayúsculas. Sin `/` se comparan
    /// con el nombre; con `/`, con la ruta relativa al proyecto.
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    /// Comandos en orden de menú.
    pub actions: Vec<FileAction>,
}

impl FileRule {
    /// Acción predeterminada: la marcada con `default` o la primera.
    pub fn default_action(&self) -> Option<&FileAction> {
        self.actions
            .iter()
            .find(|action| action.default)
            .or_else(|| self.actions.first())
    }
}

/// Un comando de una regla.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileAction {
    /// Texto del menú.
    pub label: String,
    /// Línea que se escribe en una terminal nueva. Admite `{path}`, `{rel}`,
    /// `{dir}`, `{name}`, `{stem}` y `{root}`.
    pub command: String,
    /// Directorio de trabajo de la terminal.
    #[serde(default, skip_serializing_if = "ActionCwd::is_root")]
    pub cwd: ActionCwd,
    /// Acción del doble clic y de Enter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// Directorio de trabajo de una acción.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCwd {
    /// Raíz del proyecto.
    #[default]
    Root,
    /// Carpeta del archivo.
    FileDir,
}

impl ActionCwd {
    /// Valor textual en `config.toml`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::FileDir => "file_dir",
        }
    }

    fn is_root(&self) -> bool {
        *self == Self::Root
    }
}
