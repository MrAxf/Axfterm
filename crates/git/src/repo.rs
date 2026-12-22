//! Dónde se ejecuta `git`.

use std::path::PathBuf;
use std::process::Command;

use axf_files::ProjectLocation;

/// Opciones globales de toda consulta: sin bloqueos opcionales (no se roba
/// `index.lock` a un agente que trabaja en el repo) y rutas sin escapar.
const GLOBAL_ARGS: &[&str] = &["--no-optional-locks", "-c", "core.quotepath=off"];

/// Repositorio de un proyecto: `git -C <raíz>` en el anfitrión o dentro de
/// una distro WSL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Repo {
    /// `git` del sistema anfitrión.
    Local {
        /// Ejecutable (`git` o una ruta).
        git: String,
        /// Raíz del proyecto.
        root: PathBuf,
    },
    /// `wsl.exe -d <distro> -e git …`.
    Wsl {
        /// Distro registrada.
        distro: String,
        /// Ejecutable dentro de la distro.
        git: String,
        /// Raíz POSIX dentro de la distro.
        root: String,
    },
}

impl Repo {
    /// Repo del proyecto: el de su distro si es WSL.
    pub fn for_location(location: &ProjectLocation, git: &str) -> Self {
        let git = git.trim().to_owned();
        match location {
            ProjectLocation::Local(root) => Self::Local {
                git,
                root: root.clone(),
            },
            ProjectLocation::Wsl { distro, root } => Self::Wsl {
                distro: distro.clone(),
                git,
                root: root.clone(),
            },
        }
    }

    /// Ejecutable de git.
    pub fn git(&self) -> &str {
        match self {
            Self::Local { git, .. } | Self::Wsl { git, .. } => git,
        }
    }

    /// Distro WSL, si la hay.
    pub fn distro(&self) -> Option<&str> {
        match self {
            Self::Local { .. } => None,
            Self::Wsl { distro, .. } => Some(distro),
        }
    }

    /// `true` si la raíz es una carpeta local (vigilable con `notify`).
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local { .. })
    }

    /// Proceso con argv, sin shell, en la raíz del proyecto.
    pub fn command(&self, args: &[&str]) -> Command {
        self.command_with_index(args, None)
    }

    /// Como [`Self::command`], sobre otro archivo de índice (ruta en el
    /// sistema donde corre git): el del repo no se toca.
    pub fn command_with_index(&self, args: &[&str], index: Option<&str>) -> Command {
        match self {
            Self::Local { git, root } => {
                let mut command = Command::new(git);
                command.arg("-C").arg(root).args(GLOBAL_ARGS).args(args);
                // Nunca esperar credenciales en una consulta de fondo.
                command.env("GIT_TERMINAL_PROMPT", "0");
                if let Some(index) = index {
                    command.env("GIT_INDEX_FILE", index);
                }
                command
            }
            Self::Wsl { distro, git, root } => {
                // `-e` ejecuta sin el shell de la distro: los argumentos con
                // espacios llegan tal cual.
                let variable = index.map(|index| format!("GIT_INDEX_FILE={index}"));
                let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 9);
                argv.push("-e");
                if let Some(variable) = &variable {
                    argv.extend(["env", variable.as_str()]);
                }
                argv.extend([git.as_str(), "-C", root.as_str()]);
                argv.extend_from_slice(GLOBAL_ARGS);
                argv.extend_from_slice(args);
                axf_files::wsl::command(distro, &argv)
            }
        }
    }

    /// Línea para escribir en una terminal del proyecto, que ya está en la
    /// raíz (y dentro de la distro si es WSL). `posix` elige las comillas
    /// del shell: simples (bash, zsh…) o dobles (pwsh, cmd).
    pub fn line(&self, args: &[&str], posix: bool) -> String {
        std::iter::once(self.git())
            .chain(args.iter().copied())
            .map(|arg| quote(arg, posix))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Cita `arg` solo si hace falta.
pub(crate) fn quote(arg: &str, posix: bool) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@+,%".contains(c));
    if plain {
        arg.to_owned()
    } else if posix {
        format!("'{}'", arg.replace('\'', r"'\''"))
    } else {
        format!("\"{}\"", arg.replace('"', ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn repo_follows_project_host() {
        let local = ProjectLocation::Local("C:/app".into());
        assert_eq!(
            Repo::for_location(&local, " git "),
            Repo::Local {
                git: "git".into(),
                root: "C:/app".into()
            }
        );
        let wsl = ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/a/app".into(),
        };
        let repo = Repo::for_location(&wsl, "git");
        assert_eq!(repo.distro(), Some("Ubuntu"));
        assert!(!repo.is_local());
    }

    #[test]
    fn local_command_runs_in_root_without_locks() {
        let repo = Repo::Local {
            git: "git".into(),
            root: "C:/app".into(),
        };
        let command = repo.command(&["status", "-z"]);
        assert_eq!(command.get_program(), "git");
        assert_eq!(
            args(&command),
            [
                "-C",
                "C:/app",
                "--no-optional-locks",
                "-c",
                "core.quotepath=off",
                "status",
                "-z"
            ]
        );
    }

    #[test]
    fn wsl_command_execs_git_inside_distro() {
        let repo = Repo::Wsl {
            distro: "Ubuntu".into(),
            git: "git".into(),
            root: "/home/a/mi app".into(),
        };
        let command = repo.command(&["add", "--", "a b.txt"]);
        assert_eq!(command.get_program(), "wsl.exe");
        assert_eq!(
            args(&command),
            [
                "-d",
                "Ubuntu",
                "-e",
                "git",
                "-C",
                "/home/a/mi app",
                "--no-optional-locks",
                "-c",
                "core.quotepath=off",
                "add",
                "--",
                "a b.txt"
            ]
        );
    }

    #[test]
    fn wsl_index_goes_through_env() {
        let repo = Repo::Wsl {
            distro: "Ubuntu".into(),
            git: "git".into(),
            root: "/r".into(),
        };
        let command = repo.command_with_index(&["diff"], Some("/r/.git/foto"));
        assert_eq!(
            args(&command)[2..6],
            ["-e", "env", "GIT_INDEX_FILE=/r/.git/foto", "git"]
        );
    }

    #[test]
    fn line_quotes_by_shell() {
        let repo = Repo::Local {
            git: "git".into(),
            root: "C:/app".into(),
        };
        assert_eq!(
            repo.line(&["diff", "--", "src/main.rs"], false),
            "git diff -- src/main.rs"
        );
        assert_eq!(repo.line(&["diff", "a b"], false), "git diff \"a b\"");
        assert_eq!(repo.line(&["diff", "it's"], true), r"git diff 'it'\''s'");
    }
}
