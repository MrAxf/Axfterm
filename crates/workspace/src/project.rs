//! Proyectos de la sidebar: solo clasificación, nunca dueños del layout.

use std::path::{Path, PathBuf};

use axf_config::ProfileId;
use serde::{Deserialize, Serialize};

use crate::{ProjectId, WorkspaceError};

/// Host donde viven los archivos de un proyecto.
///
/// `root` se interpreta en el dialecto de cada host: una ruta local de Windows
/// para `Local` y una ruta POSIX para `Wsl`. El motor de terminal no conoce
/// esta distinción; la app la traduce a un `SpawnSpec` (ADR 0011).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectHost {
    /// Carpeta del sistema de archivos de la app.
    #[default]
    Local,
    /// Carpeta dentro de una distribución WSL.
    Wsl {
        /// Nombre de la distro tal como lo devuelve `wsl -l -q`.
        distro: String,
    },
    /// Carpeta de una máquina remota a la que se entra con un perfil SSH
    /// guardado. Varios proyectos pueden compartir perfil.
    Ssh {
        /// Perfil SSH (`[[profiles]]` con `[profiles.ssh]`).
        profile: ProfileId,
    },
}

impl ProjectHost {
    /// Host local.
    pub const fn local() -> Self {
        Self::Local
    }

    /// Host WSL con una distro concreta.
    pub fn wsl(distro: impl Into<String>) -> Self {
        Self::Wsl {
            distro: distro.into(),
        }
    }

    /// Host SSH que entra con el perfil indicado.
    pub fn ssh(profile: impl Into<ProfileId>) -> Self {
        Self::Ssh {
            profile: profile.into(),
        }
    }

    /// `true` si los archivos no viven en el sistema de archivos de la app.
    pub const fn is_remote(&self) -> bool {
        !matches!(self, Self::Local)
    }

    /// Distro WSL, si aplica.
    pub fn wsl_distro(&self) -> Option<&str> {
        match self {
            Self::Wsl { distro } => Some(distro),
            Self::Local | Self::Ssh { .. } => None,
        }
    }

    /// Perfil SSH, si aplica.
    pub fn ssh_profile(&self) -> Option<&ProfileId> {
        match self {
            Self::Ssh { profile } => Some(profile),
            Self::Local | Self::Wsl { .. } => None,
        }
    }

    /// Etiqueta corta para la sidebar.
    pub fn label(&self) -> &str {
        match self {
            Self::Local => "Local",
            Self::Wsl { distro } => distro,
            Self::Ssh { profile } => profile.as_str(),
        }
    }
}

/// Proyecto registrado en la sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Identificador estable.
    pub id: ProjectId,
    /// Carpeta raíz absoluta en el dialecto del host.
    ///
    /// Para `Local` se guarda normalizada (sin el prefijo verbatim de Windows).
    /// Para `Wsl` es una ruta POSIX y nunca se pasa a `std::fs`; para `Ssh`,
    /// una ruta POSIX remota o `~`/`~/…`.
    pub root: PathBuf,
    /// Host de la carpeta.
    #[serde(default)]
    pub host: ProjectHost,
    /// Perfil con el que se abren las terminales del proyecto.
    ///
    /// `None` significa «perfil global por defecto». Un proyecto WSL siempre lo
    /// fija para no arrancar un shell local con una ruta Linux.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile: Option<ProfileId>,
    /// Nombre visible (por defecto, el de la carpeta).
    pub name: String,
}

impl Project {
    /// Crea un proyecto local; no canonicaliza ni deduplica (eso es del
    /// workspace).
    pub fn new(id: ProjectId, root: PathBuf, name: String) -> Self {
        Self {
            id,
            root,
            host: ProjectHost::Local,
            default_profile: None,
            name,
        }
    }

    /// Crea un proyecto con host explícito.
    pub fn with_host(id: ProjectId, root: PathBuf, host: ProjectHost, name: String) -> Self {
        Self {
            id,
            root,
            host,
            default_profile: None,
            name,
        }
    }

    /// Nombre derivado de la ruta, con fallback a la ruta completa.
    pub fn default_name(root: &Path) -> String {
        root.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| {
                root.components()
                    .next_back()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| root.display().to_string())
    }

    /// Nombre sugerido para la carpeta en el host indicado.
    pub fn suggested_name(host: &ProjectHost, root: &Path) -> String {
        match host {
            ProjectHost::Local => Self::default_name(root),
            ProjectHost::Wsl { distro } if root == Path::new("/") => distro.clone(),
            ProjectHost::Wsl { .. } => Self::default_name(root),
            ProjectHost::Ssh { profile } if root == Path::new("/") || root == Path::new("~") => {
                profile.to_string()
            }
            ProjectHost::Ssh { .. } => Self::default_name(root),
        }
    }

    /// Ruta legible para tooltips: `Ubuntu · /home/juan/app`.
    pub fn display_root(&self) -> String {
        match &self.host {
            ProjectHost::Local => self.root.display().to_string(),
            ProjectHost::Wsl { distro } => format!("{distro} · {}", self.root.display()),
            ProjectHost::Ssh { profile } => format!("{profile} · {}", posix_text(&self.root)),
        }
    }

    /// Perfil que deben usar las terminales nuevas del proyecto.
    pub fn profile_or_global<'a>(&'a self, global: &'a ProfileId) -> &'a ProfileId {
        self.default_profile.as_ref().unwrap_or(global)
    }
}

/// Resuelve la carpeta raíz pedida en el dialecto de su host.
///
/// Solo `Local` toca el sistema de archivos: canonicaliza, comprueba que es
/// una carpeta y quita el prefijo verbatim de Windows, porque el root también
/// es el CWD del PTY. Un root WSL llega ya canonicalizado por la distro y solo
/// se valida su forma POSIX (ADR 0011).
pub(crate) fn resolve_root(root: &Path, host: &ProjectHost) -> Result<PathBuf, WorkspaceError> {
    match host {
        ProjectHost::Local => {
            let canonical =
                std::fs::canonicalize(root).map_err(|error| WorkspaceError::InvalidRoot {
                    path: root.display().to_string(),
                    message: error.to_string(),
                })?;
            if !canonical.is_dir() {
                return Err(WorkspaceError::NotADirectory(canonical));
            }
            Ok(axf_core::paths::normalize(&canonical))
        }
        ProjectHost::Wsl { distro } => {
            validate_wsl_distro(distro)?;
            normalize_posix(root)
        }
        ProjectHost::Ssh { profile } => {
            validate_ssh_profile(profile)?;
            normalize_remote(root)
        }
    }
}

/// Normaliza sin tocar disco un root ya registrado (sesión restaurada).
///
/// Devuelve el root tal cual si no se puede normalizar; el saneado del
/// workspace decide qué hacer con él.
pub(crate) fn normalize_stored_root(root: &Path, host: &ProjectHost) -> PathBuf {
    match host {
        ProjectHost::Local => axf_core::paths::normalize(root),
        ProjectHost::Wsl { .. } => normalize_posix(root).unwrap_or_else(|_| root.to_path_buf()),
        ProjectHost::Ssh { .. } => normalize_remote(root).unwrap_or_else(|_| root.to_path_buf()),
    }
}

/// El perfil SSH de un proyecto es un id de perfil válido.
fn validate_ssh_profile(profile: &ProfileId) -> Result<(), WorkspaceError> {
    if profile.is_valid_slug() {
        return Ok(());
    }
    Err(WorkspaceError::InvalidHost {
        message: format!("«{profile}» no es un id de perfil SSH válido"),
    })
}

/// Ruta remota: POSIX absoluta o relativa a la carpeta de usuario (`~`,
/// `~/app`). Se guarda con `/` aunque la app corra en Windows.
fn normalize_remote(path: &Path) -> Result<PathBuf, WorkspaceError> {
    let text = posix_text(path);
    if text == "~" {
        return Ok(PathBuf::from("~"));
    }
    if let Some(rest) = text.strip_prefix("~/") {
        let rest = normalize_posix(Path::new(&format!("/{rest}")))?;
        let rest = posix_text(&rest);
        return Ok(PathBuf::from(if rest == "/" {
            "~".to_owned()
        } else {
            format!("~{rest}")
        }));
    }
    normalize_posix(Path::new(&text)).map_err(|_| WorkspaceError::InvalidHost {
        message: format!(
            "la ruta remota debe ser absoluta (/…) o empezar por ~: {}",
            path.display()
        ),
    })
}

/// Texto POSIX de una ruta remota: `PathBuf` puede haber metido `\` en
/// Windows.
pub fn posix_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn validate_wsl_distro(distro: &str) -> Result<(), WorkspaceError> {
    if distro.trim().is_empty() {
        return Err(WorkspaceError::InvalidHost {
            message: "la distribución WSL no puede estar vacía".into(),
        });
    }
    if distro.chars().any(char::is_control) {
        return Err(WorkspaceError::InvalidHost {
            message: "el nombre de la distribución WSL contiene caracteres de control".into(),
        });
    }
    Ok(())
}

/// Normaliza una ruta POSIX sin tocar el sistema de archivos.
///
/// Colapsa barras repetidas y quita la barra final, salvo en la raíz. La
/// canonicalización real (symlinks, `.`/`..`) la hace el adaptador WSL antes de
/// registrar el proyecto.
fn normalize_posix(path: &Path) -> Result<PathBuf, WorkspaceError> {
    let text = path.to_string_lossy();
    if !text.starts_with('/') {
        return Err(WorkspaceError::InvalidHost {
            message: format!(
                "la ruta WSL debe ser absoluta (empezar por /): {}",
                path.display()
            ),
        });
    }
    if text.contains('\0') {
        return Err(WorkspaceError::InvalidHost {
            message: "la ruta WSL contiene un carácter nulo".into(),
        });
    }
    let mut normalized = String::with_capacity(text.len());
    let mut previous_slash = false;
    for character in text.chars() {
        let slash = character == '/';
        if !(slash && previous_slash) {
            normalized.push(character);
        }
        previous_slash = slash;
    }
    if normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    Ok(PathBuf::from(normalized))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_roots_collapse_slashes_and_drop_the_trailing_one() {
        assert_eq!(
            normalize_posix(Path::new("//home//juan/app/")).expect("válida"),
            PathBuf::from("/home/juan/app")
        );
        assert_eq!(
            normalize_posix(Path::new("/")).expect("raíz"),
            PathBuf::from("/")
        );
        assert!(normalize_posix(Path::new("home/juan")).is_err());
    }

    #[test]
    fn wsl_root_needs_a_distro() {
        let error = resolve_root(Path::new("/home"), &ProjectHost::wsl(" ")).expect_err("vacía");
        assert!(matches!(error, WorkspaceError::InvalidHost { .. }));
    }

    #[test]
    fn ssh_roots_accept_home_relative_paths() {
        let host = ProjectHost::ssh("prod");
        let root = |text: &str| resolve_root(Path::new(text), &host);
        assert_eq!(root("~").expect("home"), PathBuf::from("~"));
        assert_eq!(root("~/").expect("home"), PathBuf::from("~"));
        assert_eq!(root("~//app/").expect("app"), PathBuf::from("~/app"));
        assert_eq!(root("/srv//web").expect("abs"), PathBuf::from("/srv/web"));
        assert!(root("app").is_err());
        for bad in ["", "-oProxyCommand=x", "a b", "Mayus"] {
            assert!(
                resolve_root(Path::new("~"), &ProjectHost::ssh(bad)).is_err(),
                "{bad:?}"
            );
        }
        assert_eq!(Project::suggested_name(&host, Path::new("~")), "prod");
        assert_eq!(Project::suggested_name(&host, Path::new("~/app")), "app");
    }

    #[test]
    fn suggested_name_of_a_wsl_root_is_the_distro() {
        let host = ProjectHost::wsl("Ubuntu");
        assert_eq!(Project::suggested_name(&host, Path::new("/")), "Ubuntu");
        assert_eq!(
            Project::suggested_name(&host, Path::new("/home/juan/app")),
            "app"
        );
    }
}
