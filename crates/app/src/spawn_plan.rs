//! Qué se arranca en una pestaña: perfil + proyecto (+ cwd recordado) →
//! `SpawnSpec` y directorio de trabajo.
//!
//! - Proyecto local: el PTY arranca en el cwd recordado de la pestaña si
//!   sigue existiendo, si no en la raíz del proyecto.
//! - Proyecto SSH: la pestaña debe usar el perfil SSH del proyecto (varios
//!   proyectos pueden compartirlo); se añade un único
//!   comando remoto `cd <dir> && exec $SHELL -l` y `-t` para tener TTY. Las
//!   variables de los agentes no cruzan: `ssh` no reenvía el entorno.
//! - Proyecto WSL: el directorio es POSIX y nunca se pasa a `std::fs`; se
//!   entrega a `wsl.exe` con `--cd`. El perfil debe apuntar a la misma distro.
//! - Entorno: las variables de los agentes (Claude Code a pantalla completa)
//!   van al shell de toda pestaña, así que también valen para un agente
//!   escrito a mano. En WSL cruzan a la distro listadas en `WSLENV`.

use std::path::PathBuf;

use axf_config::Profile;
use axf_core::SpawnSpec;
use axf_workspace::{Project, ProjectHost};

/// Arranque resuelto de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpawnPlan {
    /// Programa y argumentos.
    pub(crate) spec: SpawnSpec,
    /// Directorio de trabajo local (vacío = el del proceso).
    pub(crate) cwd: PathBuf,
}

/// Error visible en la pestaña: nunca se cae en silencio a otro shell.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SpawnPlanError {
    /// `command` del perfil no se puede tokenizar.
    #[error("el perfil «{profile}» tiene un comando inválido: {reason}")]
    Command {
        /// Perfil.
        profile: String,
        /// Motivo.
        reason: String,
    },
    /// Proyecto SSH abierto con un perfil que no es el suyo.
    #[error("el proyecto entra por SSH con el perfil «{host}», no con «{profile}»")]
    NotSsh {
        /// Perfil SSH del proyecto.
        host: String,
        /// Perfil.
        profile: String,
    },
    /// Proyecto WSL abierto con un perfil que no es de WSL.
    #[error("el proyecto está en WSL ({distro}) pero el perfil «{profile}» no arranca WSL")]
    NotWsl {
        /// Distro del proyecto.
        distro: String,
        /// Perfil.
        profile: String,
    },
}

/// Resuelve el arranque. `agent_env` son las variables que piden los agentes
/// (`AgentRegistry::tab_env`); vacío si la opción está desactivada.
pub(crate) fn plan(
    profile: &Profile,
    project: &Project,
    remembered_cwd: Option<&str>,
    agent_env: &[(String, String)],
) -> Result<SpawnPlan, SpawnPlanError> {
    let line = profile
        .command_line()
        .map_err(|error| SpawnPlanError::Command {
            profile: profile.name.clone(),
            reason: error.to_string(),
        })?;
    let mut spec = SpawnSpec::new(line.program, line.args);
    spec.env = tab_env(agent_env, profile.wsl_distro().is_some(), |name| {
        std::env::var(name).ok()
    });
    match &project.host {
        ProjectHost::Local => {
            let cwd = remembered_cwd
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
                .unwrap_or_else(|| project.root.clone());
            Ok(SpawnPlan { spec, cwd })
        }
        ProjectHost::Wsl { distro } => {
            if profile.wsl_distro().is_none() {
                return Err(SpawnPlanError::NotWsl {
                    distro: distro.clone(),
                    profile: profile.name.clone(),
                });
            }
            let dir = remembered_cwd
                .filter(|cwd| cwd.starts_with('/'))
                .map_or_else(
                    || project.root.to_string_lossy().replace('\\', "/"),
                    str::to_owned,
                );
            spec.args.push("--cd".into());
            spec.args.push(dir);
            Ok(SpawnPlan {
                spec,
                cwd: PathBuf::new(),
            })
        }
        ProjectHost::Ssh { profile: wanted } => {
            if &profile.id != wanted || profile.ssh_host().is_none() {
                return Err(SpawnPlanError::NotSsh {
                    host: wanted.to_string(),
                    profile: profile.name.clone(),
                });
            }
            spec.env.clear();
            if !spec.args.iter().any(|arg| arg == "-t" || arg == "-tt") {
                spec.args.insert(0, "-t".into());
            }
            let dir = remembered_cwd
                .filter(|cwd| cwd.starts_with('/'))
                .map_or_else(|| axf_workspace::posix_text(&project.root), str::to_owned);
            spec.args.push(format!(
                "cd {} && exec $SHELL -l",
                crate::posix::cd_arg(&dir)
            ));
            Ok(SpawnPlan {
                spec,
                cwd: PathBuf::new(),
            })
        }
    }
}

/// Variables que se añaden al shell de la pestaña.
///
/// Una que ya esté en el entorno heredado (`inherited`) no se pisa: manda la
/// elección del usuario (`CLAUDE_CODE_NO_FLICKER=0`, por ejemplo). En WSL los
/// nombres añadidos se suman a `WSLENV` para que lleguen a la distro.
fn tab_env(
    agent_env: &[(String, String)],
    wsl: bool,
    inherited: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = agent_env
        .iter()
        .filter(|(name, _)| inherited(name).is_none())
        .cloned()
        .collect();
    if wsl && !env.is_empty() {
        let current = inherited("WSLENV").unwrap_or_default();
        let names = env.iter().map(|(name, _)| name.as_str());
        let listed = wslenv_with(&current, names);
        env.push(("WSLENV".to_owned(), listed));
    }
    env
}

/// `WSLENV` con `entries` (`NOMBRE` o `NOMBRE/p`) añadidas a las de `current`.
fn wslenv_with<'a>(current: &str, entries: impl Iterator<Item = &'a str>) -> String {
    // Una entrada puede llevar banderas (`NOMBRE/u`).
    let name = |entry: &str| entry.split('/').next().unwrap_or_default().to_owned();
    let mut listed: Vec<String> = current
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect();
    for entry in entries {
        if !listed.iter().any(|known| name(known) == name(entry)) {
            listed.push(entry.to_owned());
        }
    }
    listed.join(":")
}

/// Variables de control de la pestaña: mandan sobre las heredadas y en WSL
/// cruzan a la distro (la ruta del CLI, traducida).
pub(crate) fn add_control_env(spec: &mut SpawnSpec, vars: Vec<(String, String)>, wsl: bool) {
    if wsl && !vars.is_empty() {
        let position = spec.env.iter().position(|(name, _)| name == "WSLENV");
        let current = match position {
            Some(index) => spec.env.remove(index).1,
            None => std::env::var("WSLENV").unwrap_or_default(),
        };
        let entries: Vec<String> = vars
            .iter()
            .map(|(name, _)| {
                if name == axf_control::CLI_ENV {
                    format!("{name}/p")
                } else {
                    name.clone()
                }
            })
            .collect();
        let listed = wslenv_with(&current, entries.iter().map(String::as_str));
        spec.env.push(("WSLENV".to_owned(), listed));
    }
    spec.env.extend(vars);
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_config::ProfileId;
    use axf_workspace::ProjectId;

    fn profile(command: &str) -> Profile {
        Profile::new(ProfileId::new("p"), "Perfil", command)
    }

    fn project(host: ProjectHost, root: &str) -> Project {
        Project::with_host(ProjectId::new(1), PathBuf::from(root), host, "demo".into())
    }

    #[test]
    fn local_uses_root_when_cwd_is_gone() {
        let root = std::env::temp_dir();
        let project = project(ProjectHost::Local, &root.to_string_lossy());
        let plan = plan(
            &profile("pwsh -NoLogo"),
            &project,
            Some("Z:\\no\\existe"),
            &[],
        )
        .expect("plan");
        assert_eq!(plan.spec.program, "pwsh");
        assert_eq!(plan.spec.args, vec!["-NoLogo"]);
        assert_eq!(plan.cwd, root);
    }

    #[test]
    fn wsl_passes_cd_and_prefers_remembered_posix_cwd() {
        let project = project(ProjectHost::wsl("Ubuntu"), "/home/me/app");
        let wsl = profile("wsl.exe -d Ubuntu");
        let first = plan(&wsl, &project, None, &[]).expect("plan");
        assert_eq!(
            first.spec.args,
            vec!["-d", "Ubuntu", "--cd", "/home/me/app"]
        );
        assert_eq!(first.cwd, PathBuf::new());
        let again = plan(&wsl, &project, Some("/home/me/app/src"), &[]).expect("plan");
        assert_eq!(
            again.spec.args.last().map(String::as_str),
            Some("/home/me/app/src")
        );
    }

    #[test]
    fn ssh_adds_a_tty_and_a_remote_cd() {
        let project = project(ProjectHost::ssh("p"), "~/my app");
        let ssh = profile("ssh prod");
        let first = plan(&ssh, &project, None, &flicker()).expect("plan");
        assert_eq!(
            first.spec.args,
            vec!["-t", "prod", "cd ~/'my app' && exec $SHELL -l"]
        );
        assert!(first.spec.env.is_empty(), "el entorno no cruza");
        assert_eq!(first.cwd, PathBuf::new());
        let again = plan(&profile("ssh -t prod"), &project, Some("/srv/it's"), &[]).expect("plan");
        assert_eq!(
            again.spec.args,
            vec!["-t", "prod", r"cd '/srv/it'\''s' && exec $SHELL -l"]
        );
        let mut other = profile("ssh other");
        other.id = "other".into();
        assert!(matches!(
            plan(&other, &project, None, &[]),
            Err(SpawnPlanError::NotSsh { .. })
        ));
        assert!(matches!(
            plan(&profile("pwsh"), &project, None, &[]),
            Err(SpawnPlanError::NotSsh { .. })
        ));
        assert_eq!(crate::posix::cd_arg("~"), "~");
    }

    #[test]
    fn saved_ssh_profiles_get_the_remote_cd_after_the_destination() {
        let project = project(ProjectHost::ssh("p"), "/srv/api");
        let target = axf_config::SshTarget {
            host: "box".into(),
            user: Some("me".into()),
            port: Some(2222),
            identity: None,
        };
        let ssh = Profile::ssh("p", "Box", target, "ssh");
        let plan = plan(&ssh, &project, None, &[]).expect("plan");
        assert_eq!(
            plan.spec.args,
            vec![
                "-t",
                "-p",
                "2222",
                "me@box",
                "cd '/srv/api' && exec $SHELL -l"
            ]
        );
    }

    #[test]
    fn wsl_project_rejects_local_profile() {
        let project = project(ProjectHost::wsl("Ubuntu"), "/home/me");
        assert!(matches!(
            plan(&profile("pwsh"), &project, None, &[]),
            Err(SpawnPlanError::NotWsl { .. })
        ));
    }

    #[test]
    fn control_env_crosses_to_wsl_next_to_agent_env() {
        let vars = vec![
            (axf_control::ENV_FLAG.to_owned(), "1".to_owned()),
            (axf_control::CLI_ENV.to_owned(), r"C:\axf.exe".to_owned()),
        ];
        let mut spec = SpawnSpec::new("wsl.exe", Vec::new());
        spec.env = tab_env(&flicker(), true, |_| None);
        add_control_env(&mut spec, vars.clone(), true);
        let wslenv: Vec<_> = spec.env.iter().filter(|(n, _)| n == "WSLENV").collect();
        assert_eq!(wslenv.len(), 1);
        assert_eq!(
            wslenv[0].1,
            "CLAUDE_CODE_NO_FLICKER:AXFTERM_ENV:AXFTERM_CLI/p"
        );
        let mut local = SpawnSpec::new("pwsh", Vec::new());
        add_control_env(&mut local, vars.clone(), false);
        assert_eq!(local.env, vars);
    }

    fn flicker() -> Vec<(String, String)> {
        vec![("CLAUDE_CODE_NO_FLICKER".to_owned(), "1".to_owned())]
    }

    #[test]
    fn agent_env_is_added_unless_the_user_set_it() {
        assert_eq!(tab_env(&flicker(), false, |_| None), flicker());
        let user = |name: &str| (name == "CLAUDE_CODE_NO_FLICKER").then(|| "0".to_owned());
        assert!(tab_env(&flicker(), false, user).is_empty());
        assert!(tab_env(&[], true, |_| None).is_empty());
    }

    #[test]
    fn wsl_lists_agent_env_in_wslenv() {
        let env = tab_env(&flicker(), true, |_| None);
        assert_eq!(
            env.last(),
            Some(&("WSLENV".to_owned(), "CLAUDE_CODE_NO_FLICKER".to_owned()))
        );
        let existing =
            |name: &str| (name == "WSLENV").then(|| "WT_SESSION:WT_PROFILE_ID".to_owned());
        let env = tab_env(&flicker(), true, existing);
        assert_eq!(
            env.last().map(|(_, value)| value.as_str()),
            Some("WT_SESSION:WT_PROFILE_ID:CLAUDE_CODE_NO_FLICKER")
        );
        let flagged =
            |name: &str| (name == "WSLENV").then(|| "CLAUDE_CODE_NO_FLICKER/u".to_owned());
        let env = tab_env(&flicker(), true, flagged);
        assert_eq!(
            env.last().map(|(_, value)| value.as_str()),
            Some("CLAUDE_CODE_NO_FLICKER/u")
        );
    }

    #[test]
    fn plan_carries_agent_env() {
        let root = std::env::temp_dir();
        let project = project(ProjectHost::Local, &root.to_string_lossy());
        let plan = plan(&profile("pwsh"), &project, None, &flicker()).expect("plan");
        if std::env::var_os("CLAUDE_CODE_NO_FLICKER").is_none() {
            assert_eq!(plan.spec.env, flicker());
        }
    }
}
