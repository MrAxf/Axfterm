//! Dónde se ejecuta el CLI de contenedores.

use std::process::Command;

use axf_files::ProjectLocation;

/// CLI compatible con Docker, en el anfitrión o dentro de una distro WSL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Engine {
    /// `docker …` en el sistema anfitrión.
    Local {
        /// Ejecutable (`docker`, `podman` o una ruta).
        cli: String,
    },
    /// `wsl.exe -d <distro> docker …`.
    Wsl {
        /// Distro registrada.
        distro: String,
        /// Ejecutable dentro de la distro.
        cli: String,
    },
}

impl Engine {
    /// Engine del proyecto: el de su distro si es WSL.
    pub fn for_location(location: &ProjectLocation, cli: &str) -> Self {
        let cli = cli.trim().to_owned();
        match location {
            ProjectLocation::Local(_) => Self::Local { cli },
            ProjectLocation::Wsl { distro, .. } => Self::Wsl {
                distro: distro.clone(),
                cli,
            },
        }
    }

    /// Ejecutable del CLI.
    pub fn cli(&self) -> &str {
        match self {
            Self::Local { cli } | Self::Wsl { cli, .. } => cli,
        }
    }

    /// Distro WSL, si la hay.
    pub fn distro(&self) -> Option<&str> {
        match self {
            Self::Local { .. } => None,
            Self::Wsl { distro, .. } => Some(distro),
        }
    }

    /// Proceso con argv, sin shell.
    pub fn command(&self, args: &[&str]) -> Command {
        match self {
            Self::Local { cli } => {
                let mut command = Command::new(cli);
                command.args(args);
                command
            }
            Self::Wsl { distro, cli } => {
                let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 2);
                argv.extend(["--", cli.as_str()]);
                argv.extend_from_slice(args);
                axf_files::wsl::command(distro, &argv)
            }
        }
    }

    /// Línea para escribir en una terminal del proyecto (que ya corre en la
    /// distro si es WSL). Los argumentos son ids, nombres y opciones sin
    /// espacios; los que no lo sean se citan con comillas dobles.
    pub fn line(&self, args: &[&str]) -> String {
        std::iter::once(self.cli())
            .chain(args.iter().copied())
            .map(quote)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@+,".contains(c))
    {
        arg.to_owned()
    } else {
        format!("\"{}\"", arg.replace('"', ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_follows_project_host() {
        let local = ProjectLocation::Local("C:/app".into());
        assert_eq!(
            Engine::for_location(&local, " docker "),
            Engine::Local {
                cli: "docker".into()
            }
        );
        let wsl = ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/a".into(),
        };
        let engine = Engine::for_location(&wsl, "podman");
        assert_eq!(engine.distro(), Some("Ubuntu"));
        assert_eq!(engine.cli(), "podman");
    }

    #[test]
    fn wsl_command_runs_cli_inside_distro() {
        let engine = Engine::Wsl {
            distro: "Ubuntu".into(),
            cli: "docker".into(),
        };
        let command = engine.command(&["ps", "-q"]);
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(command.get_program(), "wsl.exe");
        assert_eq!(args, ["-d", "Ubuntu", "--", "docker", "ps", "-q"]);
    }

    #[test]
    fn line_quotes_only_what_needs_it() {
        let engine = Engine::Local {
            cli: "docker".into(),
        };
        assert_eq!(
            engine.line(&["logs", "-f", "--tail", "500", "web-1"]),
            "docker logs -f --tail 500 web-1"
        );
        assert_eq!(engine.line(&["exec", "a b"]), "docker exec \"a b\"");
    }
}
