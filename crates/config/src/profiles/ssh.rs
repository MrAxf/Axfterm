//! Hosts de `~/.ssh/config` para importarlos en el asistente de perfiles SSH.
//!
//! Solo se lee la configuración del usuario: Axfterm no abre conexiones ni
//! gestiona claves. Se ofrece cada patrón de `Host` sin comodines (`*`, `?`,
//! `!`), siguiendo los `Include` (rutas relativas a `~/.ssh`, `~` expandido y
//! comodines en el nombre de archivo, como OpenSSH). Los perfiles SSH se
//! guardan en `config.toml` ([`super::SshTarget`]); esto solo los rellena.
//!
//! El acceso a disco pasa por [`SshFs`] para probarlo con un sistema de
//! archivos falso. [`ssh_config_hosts`] es bloqueante: fuera del hilo de UI.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::schema::SshConfig;

/// Profundidad máxima de `Include` anidados (la de OpenSSH).
const MAX_INCLUDE_DEPTH: usize = 16;
/// Tamaño máximo de cada archivo de configuración leído.
const MAX_SSH_CONFIG_BYTES: u64 = 256 * 1024;
/// Máximo de hosts que se ofrecen.
pub const MAX_SSH_CONFIG_HOSTS: usize = 128;
/// Icono de los perfiles SSH.
pub const SSH_ICON: &str = "tabler/server";

/// Opciones de `ssh` que consumen el token siguiente (`-p 22`, `-i clave`).
/// Tabla según `ssh(1)`.
const SSH_FLAGS_WITH_VALUE: &[char] = &[
    'B', 'b', 'c', 'D', 'E', 'e', 'F', 'I', 'i', 'J', 'L', 'l', 'm', 'O', 'o', 'p', 'Q', 'R', 'S',
    'W', 'w',
];

/// Acceso a disco que necesita el descubrimiento.
pub trait SshFs {
    /// Texto del archivo, si existe y se puede leer.
    fn read(&self, path: &Path) -> Option<String>;
    /// Archivos de un directorio (rutas completas), en cualquier orden.
    fn list(&self, dir: &Path) -> Vec<PathBuf>;
}

/// Disco real.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSshFs;

impl SshFs for SystemSshFs {
    fn read(&self, path: &Path) -> Option<String> {
        match crate::fs_util::read_bounded(path, MAX_SSH_CONFIG_BYTES) {
            Ok(text) => text,
            Err(error) => {
                tracing::debug!("no se pudo leer {}: {error}", path.display());
                None
            }
        }
    }

    fn list(&self, dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                    .map(|entry| entry.path())
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Carpeta de usuario según la plataforma (`USERPROFILE` / `HOME`).
pub fn user_home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// `~/.ssh` del usuario, exista o no.
pub fn user_ssh_dir() -> Option<PathBuf> {
    user_home().map(|home| home.join(".ssh"))
}

/// Hosts de `~/.ssh/config` del sistema real, sin los excluidos.
pub fn ssh_config_hosts(config: &SshConfig) -> Vec<String> {
    match user_home() {
        Some(home) => ssh_config_hosts_with(config, &SystemSshFs, &home),
        None => Vec::new(),
    }
}

/// [`ssh_config_hosts`] sobre un disco y una carpeta de usuario dados.
pub fn ssh_config_hosts_with(config: &SshConfig, fs: &dyn SshFs, home: &Path) -> Vec<String> {
    let mut reader = Reader {
        fs,
        home,
        ssh_dir: home.join(".ssh"),
        visited: HashSet::new(),
        hosts: Vec::new(),
    };
    let main = reader.ssh_dir.join("config");
    reader.read_file(&main, 0);
    let mut seen = HashSet::new();
    reader
        .hosts
        .into_iter()
        .filter(|host| !config.is_excluded(host))
        .filter(|host| seen.insert(host.to_ascii_lowercase()))
        .take(MAX_SSH_CONFIG_HOSTS)
        .collect()
}

/// Destino de una línea tokenizada de `ssh` (`host`, `user@host` o una URI
/// `ssh://`): el primer argumento posicional.
pub fn ssh_host_from(program: &str, args: &[String]) -> Option<String> {
    let stem = Path::new(program).file_stem()?.to_str()?;
    if !stem.eq_ignore_ascii_case("ssh") {
        return None;
    }
    let mut arguments = args.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            return arguments.next().filter(|host| !host.is_empty()).cloned();
        }
        let Some(flags) = argument.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            return (!argument.is_empty()).then(|| argument.clone());
        };
        for (index, flag) in flags.char_indices() {
            if SSH_FLAGS_WITH_VALUE.contains(&flag) {
                // `-p22` lleva el valor pegado; `-p 22`, en el token siguiente.
                if index + flag.len_utf8() == flags.len() {
                    arguments.next();
                }
                break;
            }
        }
    }
    None
}

/// Lector recursivo con guardia de ciclos.
struct Reader<'a> {
    fs: &'a dyn SshFs,
    home: &'a Path,
    ssh_dir: PathBuf,
    visited: HashSet<String>,
    hosts: Vec<String>,
}

impl Reader<'_> {
    fn read_file(&mut self, path: &Path, depth: usize) {
        if depth > MAX_INCLUDE_DEPTH || !self.visited.insert(visit_key(path)) {
            return;
        }
        let Some(text) = self.fs.read(path) else {
            return;
        };
        for line in text.lines() {
            let Some((keyword, args)) = split_line(line) else {
                continue;
            };
            if keyword.eq_ignore_ascii_case("host") {
                self.hosts
                    .extend(args.into_iter().filter(|host| is_concrete_host(host)));
            } else if keyword.eq_ignore_ascii_case("include") {
                for pattern in args {
                    for file in self.expand_include(&pattern) {
                        self.read_file(&file, depth + 1);
                    }
                }
            }
        }
    }

    /// Archivos de un `Include`, en orden alfabético si hay comodines.
    fn expand_include(&self, pattern: &str) -> Vec<PathBuf> {
        let home_relative = pattern
            .strip_prefix("~/")
            .or_else(|| pattern.strip_prefix("~\\").filter(|_| cfg!(windows)));
        let path = match home_relative {
            Some(rest) => self.home.join(rest),
            None => {
                let path = PathBuf::from(pattern);
                if path.is_absolute() || path.has_root() {
                    path
                } else {
                    self.ssh_dir.join(path)
                }
            }
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Vec::new();
        };
        if !name.contains(['*', '?']) {
            return vec![path];
        }
        let Some(dir) = path.parent() else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = self
            .fs
            .list(dir)
            .into_iter()
            .filter(|file| {
                file.file_name()
                    .and_then(|file| file.to_str())
                    .is_some_and(|file| wildcard_match(name, file))
            })
            .collect();
        files.sort();
        files
    }
}

/// Clave para la guardia de ciclos: mismo archivo con otro separador u
/// otras mayúsculas (Windows) cuenta como visitado.
fn visit_key(path: &Path) -> String {
    let key = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        key.to_lowercase()
    } else {
        key
    }
}

/// Palabra clave y argumentos de una línea (`Clave valor`, `Clave=valor`,
/// comillas dobles, comentarios `#`).
fn split_line(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line
        .find(|character: char| character.is_whitespace() || character == '=')
        .unwrap_or(line.len());
    let keyword = line[..end].to_owned();
    let rest = line[end..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest);
    Some((keyword, split_args(rest)))
}

fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut has_token = false;
    for character in text.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                has_token = true;
            }
            '#' if !quoted && !has_token => break,
            character if character.is_whitespace() && !quoted => {
                if has_token {
                    args.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            character => {
                current.push(character);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(current);
    }
    args
}

/// `true` si el patrón nombra un host concreto que se puede pasar a `ssh`.
fn is_concrete_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && !host.contains(['*', '?', '!'])
        && !host
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

/// Comodines `*` y `?` sobre un nombre de archivo.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((star_p, star_t)) = star {
            p = star_p + 1;
            t = star_t + 1;
            star = Some((star_p, star_t + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|character| *character == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeFs(HashMap<PathBuf, String>);

    impl FakeFs {
        fn with(mut self, path: &str, text: &str) -> Self {
            self.0.insert(PathBuf::from(path), text.to_owned());
            self
        }
    }

    /// Las rutas de prueba usan `/`; en Windows `join` mete `\\`.
    fn unix(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    impl SshFs for FakeFs {
        fn read(&self, path: &Path) -> Option<String> {
            self.0.get(&PathBuf::from(unix(path))).cloned()
        }

        fn list(&self, dir: &Path) -> Vec<PathBuf> {
            let dir = unix(dir);
            self.0
                .keys()
                .filter(|path| path.parent().map(unix).as_deref() == Some(dir.as_str()))
                .cloned()
                .collect()
        }
    }

    fn home() -> PathBuf {
        PathBuf::from("/home/me")
    }

    fn hosts(fs: &FakeFs, config: &SshConfig) -> Vec<String> {
        ssh_config_hosts_with(config, fs, &home())
    }

    #[test]
    fn concrete_hosts_are_listed_in_order() {
        let fs = FakeFs::default().with(
            "/home/me/.ssh/config",
            "# comentario\n\
             Host prod staging \"db 1\"\n  User deploy\n\
             Host *.internal !bad web?\n\
             host=Bastion\n\
             HOST   prod   # repetido\n\
             Match host foo\n  User x\n\
             Host github.com\n",
        );
        assert_eq!(
            hosts(&fs, &SshConfig::default()),
            vec!["prod", "staging", "Bastion"]
        );
    }

    #[test]
    fn includes_follow_globs_and_survive_cycles() {
        let fs = FakeFs::default()
            .with(
                "/home/me/.ssh/config",
                "Include config.d/*.conf ~/extra\nHost main\n",
            )
            .with("/home/me/.ssh/config.d/b.conf", "Host bravo\n")
            .with(
                "/home/me/.ssh/config.d/a.conf",
                "Host alpha\nInclude ~/.ssh/config\n",
            )
            .with("/home/me/.ssh/config.d/notes.txt", "Host nope\n")
            .with("/home/me/extra", "Host extra\n");
        assert_eq!(
            hosts(&fs, &SshConfig::default()),
            vec!["alpha", "bravo", "extra", "main"]
        );
    }

    #[test]
    fn excluded_hosts_are_skipped() {
        let fs = FakeFs::default().with("/home/me/.ssh/config", "Host a b\n");
        let custom = SshConfig {
            exclude: vec!["B".into()],
            ..SshConfig::default()
        };
        assert_eq!(hosts(&fs, &custom), vec!["a"]);
    }

    #[test]
    fn missing_config_yields_nothing() {
        assert!(hosts(&FakeFs::default(), &SshConfig::default()).is_empty());
    }

    #[test]
    fn ssh_host_skips_options_with_values() {
        let host = |line: &[&str]| {
            let args: Vec<String> = line[1..].iter().map(|arg| (*arg).to_owned()).collect();
            ssh_host_from(line[0], &args)
        };
        assert_eq!(host(&["ssh", "-t", "prod"]).as_deref(), Some("prod"));
        assert_eq!(
            host(&["ssh.exe", "-p", "2222", "-tA", "me@box"]).as_deref(),
            Some("me@box")
        );
        assert_eq!(host(&["ssh", "-p2222", "box"]).as_deref(), Some("box"));
        assert_eq!(
            host(&["ssh", "-o", "X=y", "--", "box"]).as_deref(),
            Some("box")
        );
        assert_eq!(host(&["ssh", "-t"]), None);
        assert_eq!(host(&["pwsh", "box"]), None);
    }

    #[test]
    fn wildcards_match_file_names() {
        assert!(wildcard_match("*.conf", "a.conf"));
        assert!(wildcard_match("h?st*", "host-1"));
        assert!(!wildcard_match("*.conf", "a.txt"));
        assert!(wildcard_match("*", ""));
    }
}
