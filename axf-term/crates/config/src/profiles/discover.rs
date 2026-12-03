//! Descubrimiento local de perfiles de terminal.
//!
//! El conocimiento de dominio vive en tablas de candidatos por plataforma
//! ([`WINDOWS_CANDIDATES`], [`UNIX_CANDIDATES`]): cada candidato declara su id
//! estable, nombre, icono, argumentos y las ubicaciones donde buscarlo, en
//! orden. El acceso al sistema (entorno, existencia de archivos, registro,
//! `wsl.exe`) pasa por [`DiscoveryHost`] para poder probarlo con un entorno
//! falso.
//!
//! [`discover`] es síncrono y puede tardar (lanza `wsl.exe` con timeout): el
//! llamador lo ejecuta fuera del hilo de UI.

use super::tokenize::quote_token;
use super::wsl::{is_hidden_distro, wsl_profile};
use super::{Profile, ProfileId, fallback_profile, slugify};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Plataforma cuyas reglas de descubrimiento se aplican.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Windows: ConPTY, PowerShell, Git Bash, MSYS2 y WSL.
    Windows,
    /// macOS, Linux y otros Unix.
    Unix,
}

impl Platform {
    /// Plataforma de la build actual.
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    const fn path_separator(self) -> char {
        match self {
            Self::Windows => ';',
            Self::Unix => ':',
        }
    }
}

/// Acceso al sistema que necesita el descubrimiento.
pub trait DiscoveryHost {
    /// Variable de entorno.
    fn var(&self, name: &str) -> Option<OsString>;
    /// `true` si la ruta existe y es un archivo.
    fn is_file(&self, path: &Path) -> bool;
    /// Ruta canónica para deduplicar enlaces; por defecto, la misma ruta.
    fn canonicalize(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }
    /// `InstallPath` de Git for Windows según el registro.
    fn git_install_path(&self) -> Option<PathBuf>;
    /// Distros de WSL instaladas.
    fn wsl_distros(&self) -> Result<Vec<String>, String>;
}

/// Host real: entorno del proceso, disco, registro y `wsl.exe`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemHost;

impl DiscoveryHost for SystemHost {
    fn var(&self, name: &str) -> Option<OsString> {
        std::env::var_os(name)
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn canonicalize(&self, path: &Path) -> PathBuf {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    fn git_install_path(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            registry::git_install_path()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn wsl_distros(&self) -> Result<Vec<String>, String> {
        super::wsl::wsl_distros()
    }
}

/// Perfil detectado junto al ejecutable resuelto (para extraer su icono).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedProfile {
    /// Perfil listo para escribir en `config.toml`.
    pub profile: Profile,
    /// Ejecutable resuelto, si se conoce.
    pub executable: Option<PathBuf>,
}

/// Resultado del descubrimiento, en orden de menú. Nunca está vacío.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    /// Perfiles detectados.
    pub profiles: Vec<DetectedProfile>,
}

/// Preferencia para el perfil por defecto; si no hay ninguno, el primero.
const DEFAULT_PREFERENCE: &[&str] = &["pwsh", "powershell", "git-bash"];

impl Discovery {
    /// Perfil por defecto: `pwsh` > `powershell` > `git-bash` > el primero.
    pub fn default_profile(&self) -> ProfileId {
        DEFAULT_PREFERENCE
            .iter()
            .find_map(|id| {
                self.profiles
                    .iter()
                    .find(|detected| detected.profile.id.as_str() == *id)
            })
            .or_else(|| self.profiles.first())
            .map(|detected| detected.profile.id.clone())
            .unwrap_or_else(|| fallback_profile().id)
    }

    /// Solo los perfiles.
    pub fn profiles_only(&self) -> Vec<Profile> {
        self.profiles
            .iter()
            .map(|detected| detected.profile.clone())
            .collect()
    }
}

/// Dónde buscar el ejecutable de un candidato.
#[derive(Clone, Copy, Debug)]
enum Locate {
    /// Nombre a buscar en `PATH` (en Windows se añade `.exe`).
    Path(&'static str),
    /// `%VAR%` (o `$VAR`) seguido de componentes.
    Env(&'static str, &'static [&'static str]),
    /// Ruta absoluta fija.
    Fixed(&'static str),
    /// `InstallPath` de Git for Windows seguido de componentes.
    GitInstall(&'static [&'static str]),
}

/// Candidato de perfil.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    args: &'static [&'static str],
    locate: &'static [Locate],
    /// Si se aceptan rutas bajo `System32`. `bash.exe` de `System32` es el
    /// lanzador de WSL, no Git Bash.
    allow_system32: bool,
}

const TERMINAL_ICON: &str = "tabler/terminal-2";
const POWERSHELL_ICON: &str = "brand/powershell";

/// Candidatos de Windows, en orden de menú.
const WINDOWS_CANDIDATES: &[Candidate] = &[
    Candidate {
        id: "pwsh",
        name: "PowerShell 7",
        icon: POWERSHELL_ICON,
        args: &["-NoLogo"],
        locate: &[
            Locate::Path("pwsh"),
            Locate::Env("ProgramFiles", &["PowerShell", "7", "pwsh.exe"]),
        ],
        allow_system32: false,
    },
    Candidate {
        id: "powershell",
        name: "Windows PowerShell",
        icon: POWERSHELL_ICON,
        args: &["-NoLogo"],
        locate: &[
            Locate::Env(
                "SystemRoot",
                &["System32", "WindowsPowerShell", "v1.0", "powershell.exe"],
            ),
            Locate::Path("powershell"),
        ],
        allow_system32: true,
    },
    Candidate {
        id: "cmd",
        name: "Símbolo del sistema",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[
            Locate::Env("SystemRoot", &["System32", "cmd.exe"]),
            Locate::Path("cmd"),
        ],
        allow_system32: true,
    },
    Candidate {
        id: "git-bash",
        name: "Git Bash",
        icon: "brand/git",
        args: &["--login", "-i"],
        // Nunca `PATH`: el primer `bash.exe` suele ser el lanzador de WSL.
        locate: &[
            Locate::GitInstall(&["bin", "bash.exe"]),
            Locate::Env("ProgramFiles", &["Git", "bin", "bash.exe"]),
            Locate::Env("ProgramFiles(x86)", &["Git", "bin", "bash.exe"]),
            Locate::Env("LOCALAPPDATA", &["Programs", "Git", "bin", "bash.exe"]),
        ],
        allow_system32: false,
    },
    Candidate {
        id: "msys2-bash",
        name: "MSYS2 Bash",
        icon: TERMINAL_ICON,
        args: &["-l"],
        locate: &[Locate::Fixed(r"C:\msys64\usr\bin\bash.exe")],
        allow_system32: false,
    },
    Candidate {
        id: "msys2-zsh",
        name: "MSYS2 Zsh",
        icon: TERMINAL_ICON,
        args: &["-l"],
        locate: &[Locate::Fixed(r"C:\msys64\usr\bin\zsh.exe")],
        allow_system32: false,
    },
    Candidate {
        id: "msys2-fish",
        name: "MSYS2 Fish",
        icon: "brand/fish",
        args: &["-l"],
        locate: &[Locate::Fixed(r"C:\msys64\usr\bin\fish.exe")],
        allow_system32: false,
    },
    Candidate {
        id: "nu",
        name: "Nushell",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[Locate::Path("nu")],
        allow_system32: false,
    },
];

/// Candidatos de Unix, en orden de menú (tras `$SHELL`).
const UNIX_CANDIDATES: &[Candidate] = &[
    Candidate {
        id: "bash",
        name: "Bash",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[Locate::Path("bash"), Locate::Fixed("/bin/bash")],
        allow_system32: true,
    },
    Candidate {
        id: "zsh",
        name: "Zsh",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[Locate::Path("zsh"), Locate::Fixed("/bin/zsh")],
        allow_system32: true,
    },
    Candidate {
        id: "fish",
        name: "Fish",
        icon: "brand/fish",
        args: &[],
        locate: &[Locate::Path("fish")],
        allow_system32: true,
    },
    Candidate {
        id: "nu",
        name: "Nushell",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[Locate::Path("nu")],
        allow_system32: true,
    },
    Candidate {
        id: "pwsh",
        name: "PowerShell",
        icon: POWERSHELL_ICON,
        args: &[],
        locate: &[Locate::Path("pwsh")],
        allow_system32: true,
    },
    Candidate {
        id: "sh",
        name: "sh",
        icon: TERMINAL_ICON,
        args: &[],
        locate: &[Locate::Fixed("/bin/sh"), Locate::Path("sh")],
        allow_system32: true,
    },
];

/// Descubre perfiles en el sistema real. Bloqueante: fuera del hilo de UI.
pub fn discover() -> Discovery {
    discover_with(Platform::current(), &SystemHost)
}

/// Descubre perfiles con las reglas de `platform` sobre un host dado.
pub fn discover_with(platform: Platform, host: &dyn DiscoveryHost) -> Discovery {
    let mut found = Found::default();
    match platform {
        Platform::Windows => {
            for candidate in WINDOWS_CANDIDATES {
                if let Some(path) = locate(platform, host, candidate) {
                    found.push(host, build(candidate.id, candidate, &path), path);
                }
            }
            discover_wsl(host, &mut found);
        }
        Platform::Unix => {
            discover_login_shell(host, &mut found);
            for candidate in UNIX_CANDIDATES {
                if let Some(path) = locate(platform, host, candidate) {
                    found.push(host, build(candidate.id, candidate, &path), path);
                }
            }
        }
    }
    let mut profiles = found.profiles;
    if profiles.is_empty() {
        profiles.push(DetectedProfile {
            profile: fallback_profile(),
            executable: None,
        });
    }
    Discovery { profiles }
}

/// Acumulador que deduplica por id y por ejecutable canónico.
#[derive(Default)]
struct Found {
    profiles: Vec<DetectedProfile>,
    executables: Vec<PathBuf>,
}

impl Found {
    fn push(&mut self, host: &dyn DiscoveryHost, profile: Profile, executable: PathBuf) {
        let canonical = host.canonicalize(&executable);
        if self.has_id(&profile.id) || self.executables.contains(&canonical) {
            return;
        }
        self.executables.push(canonical);
        self.profiles.push(DetectedProfile {
            profile,
            executable: Some(executable),
        });
    }

    fn has_id(&self, id: &ProfileId) -> bool {
        self.profiles
            .iter()
            .any(|detected| &detected.profile.id == id)
    }
}

/// `$SHELL` va primero en Unix; si coincide con un candidato conocido hereda
/// su id, nombre e icono.
fn discover_login_shell(host: &dyn DiscoveryHost, found: &mut Found) {
    let Some(shell) = host
        .var("SHELL")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() || path.has_root())
        .filter(|path| host.is_file(path))
    else {
        return;
    };
    let stem = shell
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("shell")
        .to_owned();
    let known = UNIX_CANDIDATES.iter().find(|candidate| {
        candidate
            .locate
            .iter()
            .any(|l| matches!(l, Locate::Path(name) if *name == stem))
    });
    let profile = match known {
        Some(candidate) => build(candidate.id, candidate, &shell),
        None => {
            let generic = Candidate {
                id: "shell",
                name: "Shell",
                icon: TERMINAL_ICON,
                args: &[],
                locate: &[],
                allow_system32: true,
            };
            let mut profile = build(&slugify(&stem), &generic, &shell);
            profile.name = stem;
            profile
        }
    };
    found.push(host, profile, shell);
}

/// Distros de WSL como perfiles `wsl.exe -d <distro>`.
fn discover_wsl(host: &dyn DiscoveryHost, found: &mut Found) {
    let distros = match host.wsl_distros() {
        Ok(distros) => distros,
        Err(error) => {
            tracing::debug!("sin perfiles WSL: {error}");
            return;
        }
    };
    let executable = host
        .var("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("wsl.exe"))
        .filter(|path| host.is_file(path));
    for distro in distros.iter().filter(|name| !is_hidden_distro(name)) {
        let profile = wsl_profile(distro);
        if found.has_id(&profile.id) {
            continue;
        }
        found.profiles.push(DetectedProfile {
            profile,
            executable: executable.clone(),
        });
    }
}

/// Primera ubicación válida de un candidato.
fn locate(platform: Platform, host: &dyn DiscoveryHost, candidate: &Candidate) -> Option<PathBuf> {
    candidate
        .locate
        .iter()
        .flat_map(|rule| expand(platform, host, *rule))
        .find(|path| (candidate.allow_system32 || !is_system32(path)) && host.is_file(path))
}

/// Rutas concretas de una regla de búsqueda.
fn expand(platform: Platform, host: &dyn DiscoveryHost, rule: Locate) -> Vec<PathBuf> {
    match rule {
        Locate::Path(name) => {
            let file = match platform {
                Platform::Windows => format!("{name}.exe"),
                Platform::Unix => name.to_owned(),
            };
            host.var("PATH")
                .map(|value| {
                    value
                        .to_string_lossy()
                        .split(platform.path_separator())
                        .map(|dir| dir.trim().trim_matches('"'))
                        .filter(|dir| !dir.is_empty())
                        .map(|dir| PathBuf::from(dir).join(&file))
                        .collect()
                })
                .unwrap_or_default()
        }
        Locate::Env(var, parts) => host
            .var(var)
            .filter(|value| !value.is_empty())
            .map(|base| vec![join(PathBuf::from(base), parts)])
            .unwrap_or_default(),
        Locate::Fixed(path) => vec![PathBuf::from(path)],
        Locate::GitInstall(parts) => host
            .git_install_path()
            .map(|base| vec![join(base, parts)])
            .unwrap_or_default(),
    }
}

fn join(mut base: PathBuf, parts: &[&str]) -> PathBuf {
    for part in parts {
        base.push(part);
    }
    base
}

/// `true` si la ruta pasa por `System32`, `SysWOW64` o `Sysnative`.
fn is_system32(path: &Path) -> bool {
    path.to_string_lossy().split(['\\', '/']).any(|part| {
        ["system32", "syswow64", "sysnative"]
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name))
    })
}

/// Perfil a partir de un candidato y su ejecutable resuelto.
fn build(id: &str, candidate: &Candidate, executable: &Path) -> Profile {
    let mut command = quote_token(&executable.display().to_string());
    for arg in candidate.args {
        command.push(' ');
        command.push_str(&quote_token(arg));
    }
    Profile::new(id, candidate.name, command).with_icon(candidate.icon)
}

#[cfg(windows)]
mod registry {
    //! Lectura de `InstallPath` de Git for Windows.

    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };

    /// `HKLM` (instalación global) y luego `HKCU` (por usuario).
    pub(super) fn git_install_path() -> Option<PathBuf> {
        let subkey: Vec<u16> = "SOFTWARE\\GitForWindows\0".encode_utf16().collect();
        let value: Vec<u16> = "InstallPath\0".encode_utf16().collect();
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let mut buffer = vec![0u16; 1024];
            let mut bytes = u32::try_from(buffer.len() * 2).unwrap_or(0);
            // SAFETY: `subkey` y `value` son UTF-16 terminados en NUL y viven
            // durante la llamada; `buffer` tiene `bytes` bytes escribibles y
            // `RegGetValueW` no escribe más de lo indicado en `pcbdata`.
            // `pdwtype` admite nulo según la documentación de Win32.
            let status = unsafe {
                RegGetValueW(
                    root,
                    subkey.as_ptr(),
                    value.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buffer.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if status != ERROR_SUCCESS {
                continue;
            }
            let units = (bytes as usize / 2).min(buffer.len());
            let text = &buffer[..units];
            let end = text.iter().position(|unit| *unit == 0).unwrap_or(units);
            let path = PathBuf::from(OsString::from_wide(&text[..end]));
            if !path.as_os_str().is_empty() {
                return Some(path);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
