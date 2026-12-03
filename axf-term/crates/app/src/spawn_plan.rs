//! Qué se arranca en una pestaña: perfil + proyecto (+ cwd recordado) →
//! `SpawnSpec` y directorio de trabajo.
//!
//! - Proyecto local: el PTY arranca en el cwd recordado de la pestaña si
//!   sigue existiendo, si no en la raíz del proyecto.
//! - Proyecto WSL: el directorio es POSIX y nunca se pasa a `std::fs`; se
//!   entrega a `wsl.exe` con `--cd`. El perfil debe apuntar a la misma distro.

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
    /// Proyecto WSL abierto con un perfil que no es de WSL.
    #[error("el proyecto está en WSL ({distro}) pero el perfil «{profile}» no arranca WSL")]
    NotWsl {
        /// Distro del proyecto.
        distro: String,
        /// Perfil.
        profile: String,
    },
}

/// Resuelve el arranque.
pub(crate) fn plan(
    profile: &Profile,
    project: &Project,
    remembered_cwd: Option<&str>,
) -> Result<SpawnPlan, SpawnPlanError> {
    let line = profile
        .command_line()
        .map_err(|error| SpawnPlanError::Command {
            profile: profile.name.clone(),
            reason: error.to_string(),
        })?;
    let mut spec = SpawnSpec::new(line.program, line.args);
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
    }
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
        let plan = plan(&profile("pwsh -NoLogo"), &project, Some("Z:\\no\\existe")).expect("plan");
        assert_eq!(plan.spec.program, "pwsh");
        assert_eq!(plan.spec.args, vec!["-NoLogo"]);
        assert_eq!(plan.cwd, root);
    }

    #[test]
    fn wsl_passes_cd_and_prefers_remembered_posix_cwd() {
        let project = project(ProjectHost::wsl("Ubuntu"), "/home/me/app");
        let wsl = profile("wsl.exe -d Ubuntu");
        let first = plan(&wsl, &project, None).expect("plan");
        assert_eq!(
            first.spec.args,
            vec!["-d", "Ubuntu", "--cd", "/home/me/app"]
        );
        assert_eq!(first.cwd, PathBuf::new());
        let again = plan(&wsl, &project, Some("/home/me/app/src")).expect("plan");
        assert_eq!(
            again.spec.args.last().map(String::as_str),
            Some("/home/me/app/src")
        );
    }

    #[test]
    fn wsl_project_rejects_local_profile() {
        let project = project(ProjectHost::wsl("Ubuntu"), "/home/me");
        assert!(matches!(
            plan(&profile("pwsh"), &project, None),
            Err(SpawnPlanError::NotWsl { .. })
        ));
    }
}
