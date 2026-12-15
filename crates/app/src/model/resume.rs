//! Reabrir al arrancar lo que había en cada pestaña: el agente (en su misma
//! sesión) y el texto que quedó sin enviar.
//!
//! Mientras la app corre se sigue qué agente vive en cada pestaña y se busca
//! su sesión en segundo plano; el resultado va a `session.json` con el
//! guardado normal, así que sobrevive también a un cierre brusco. Al salir,
//! `quit` hace una última resolución con el estado definitivo.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use axf_agents::{
    AgentKind, AgentSession, AgentSessionId, AgentSpec, SessionLookup, SessionRoots, find_sessions,
    has_session_files,
};
use axf_files::ProjectLocation;
use axf_ui::gpui::Context;
use axf_workspace::{AgentResume, ProjectHost, TabId, TabResume};

use super::AppModel;
use super::launch_agent::LaunchStep;

/// Cada cuánto se vuelve a buscar la sesión de un agente vivo.
const RESOLVE_EVERY: Duration = Duration::from_secs(20);
/// Tope de espera de `wsl.exe` al averiguar el home de una distro.
const WSL_HOME_TIMEOUT: Duration = Duration::from_secs(5);

/// Seguimiento de agentes para reanudarlos.
#[derive(Debug, Default)]
pub(super) struct ResumeTracker {
    /// Pestañas con un agente vivo visto, y la sesión runtime que se sigue.
    tracked: HashMap<TabId, AgentSessionId>,
    /// Última búsqueda de sesión en disco por pestaña.
    last_resolve: HashMap<TabId, Instant>,
    /// Home de cada distro WSL, visto desde Windows.
    wsl_homes: HashMap<String, PathBuf>,
}

/// Búsqueda de la sesión de un agente en sus ficheros, lista para correr
/// fuera del hilo de UI.
#[derive(Clone, Debug)]
pub(super) struct ResolveJob {
    kind: AgentKind,
    cwd: String,
    started: SystemTime,
    /// Distro y, si ya se conoce, su home.
    wsl: Option<(String, Option<PathBuf>)>,
}

/// Resultado de una búsqueda.
#[derive(Debug)]
pub(super) struct Resolved {
    /// Id de la sesión, si se encontró.
    pub(super) session_id: Option<String>,
    /// Home de una distro averiguado por el camino, para la caché.
    pub(super) wsl_home: Option<(String, PathBuf)>,
}

impl ResolveJob {
    /// Bloquea (disco y quizá `wsl.exe`): llamar fuera del hilo de UI.
    pub(super) fn run(self) -> Resolved {
        let mut learned = None;
        let roots = match &self.wsl {
            None => Some(SessionRoots::from_env()),
            Some((_, Some(home))) => Some(SessionRoots::for_home(home.clone())),
            Some((distro, None)) => wsl_home(distro).map(|home| {
                learned = Some((distro.clone(), home.clone()));
                SessionRoots::for_home(home)
            }),
        };
        let session_id = roots.and_then(|roots| {
            let lookup = SessionLookup {
                key: 0,
                started: self.started,
            };
            find_sessions(&self.kind, &roots, &self.cwd, &[lookup])
                .into_iter()
                .next()
                .map(|(_, id)| id)
        });
        Resolved {
            session_id,
            wsl_home: learned,
        }
    }
}

/// Home de una distro como ruta UNC (`\\wsl.localhost\Ubuntu\home\ana`).
fn wsl_home(distro: &str) -> Option<PathBuf> {
    let command = axf_files::wsl::command(distro, &["-e", "sh", "-c", "printf %s \"$HOME\""]);
    let output = axf_files::wsl::run(command, WSL_HOME_TIMEOUT).ok()?;
    if !output.status.success() {
        return None;
    }
    let home = axf_files::wsl::decode(&output.stdout).trim().to_owned();
    home.starts_with('/').then(|| {
        ProjectLocation::Wsl {
            distro: distro.to_owned(),
            root: home,
        }
        .native_path("")
    })
}

/// Agente vivo de la pestaña que se reanudaría.
pub(super) fn alive_agent(sessions: &[AgentSession]) -> Option<&AgentSession> {
    sessions.iter().find(|session| session.alive)
}

/// Id rápido, sin disco: el que reportó por OSC 7501 o el de su argv.
fn quick_session_id(session: &AgentSession, title: Option<&str>) -> Option<String> {
    session
        .resume_session_id(title)
        .filter(|id| session.spec.is_resumable_session_id(id))
        .map(str::to_owned)
        .or_else(|| session.argv_session_id())
}

impl AppModel {
    /// Pasos para reabrir lo que había en la pestaña al cerrar la app.
    pub(super) fn resume_steps(&mut self, tab: TabId, resume: TabResume) -> Vec<LaunchStep> {
        let mut steps = Vec::new();
        let Some(agent) = resume.agent else {
            steps.extend(resume.pending_input.map(LaunchStep::Type));
            return steps;
        };
        if !self.config.agents.resume_on_restore {
            // El texto pendiente era para el agente: sin él no tiene sentido.
            return steps;
        }
        let Some(line) = self.resume_line(tab, &agent) else {
            return steps;
        };
        self.launched.insert(tab, line.clone());
        steps.push(LaunchStep::Command(line));
        steps.extend(resume.pending_input.map(LaunchStep::Type));
        // Se conserva hasta que el agente reaparezca (o se vea que no está),
        // por si la app se cierra antes.
        self.workspace.set_tab_agent(tab, Some(agent));
        steps
    }

    /// Línea que reabre el agente: su sesión si se conoce; si el agente deja
    /// sus sesiones en disco y no había ninguna, aún no hubo conversación y
    /// se abre limpio; si no, su «continuar la última».
    fn resume_line(&self, tab: TabId, agent: &AgentResume) -> Option<String> {
        let spec = self.agents.registry().get(&AgentKind::new(&agent.kind))?;
        let base = self
            .workspace
            .tab(tab)
            .and_then(|tab| self.profile(&tab.profile_id))
            .and_then(|profile| profile.agent_command(spec.id.as_str()));
        let line = match agent.session_id.as_deref() {
            Some(id) => spec.resume_command(base, Some(id)),
            None if has_session_files(&spec.id) => None,
            None => spec.resume_command(base, None),
        };
        Some(line.unwrap_or_else(|| spec.launch_command(base)))
    }

    /// Comandos con los que pudo lanzarse el agente de la pestaña.
    pub(super) fn agent_commands(&self, tab: TabId, spec: &AgentSpec) -> Vec<String> {
        let mut commands = Vec::new();
        if let Some(line) = self.launched.get(&tab) {
            commands.push(line.clone());
        }
        if let Some(command) = self
            .workspace
            .tab(tab)
            .and_then(|tab| self.profile(&tab.profile_id))
            .and_then(|profile| profile.agent_command(spec.id.as_str()))
        {
            commands.push(command.to_owned());
        }
        commands
    }

    /// Resumen del agente vivo de la pestaña y la búsqueda de su sesión.
    pub(super) fn agent_snapshot(
        &self,
        tab: TabId,
    ) -> Option<(Arc<AgentSpec>, AgentResume, Option<ResolveJob>)> {
        let session = alive_agent(self.agents.sessions(tab))?;
        let info = self.workspace.tab(tab)?;
        let quick = quick_session_id(session, Some(&info.title));
        // Lo ya resuelto para esta misma sesión runtime se conserva.
        let known = info
            .resume
            .agent
            .as_ref()
            .filter(|agent| agent.kind == session.kind().as_str())
            .filter(|_| self.resume.tracked.get(&tab) == Some(&session.id))
            .and_then(|agent| agent.session_id.clone());
        let project = self.workspace.project(info.project_id)?;
        let profile = self.profile(&info.profile_id);
        // Un agente por SSH guarda sus sesiones en la otra máquina: se
        // reanuda con su «continuar», sin buscar el id en disco.
        let remote = project.host.ssh_profile().is_some()
            || profile.and_then(axf_config::Profile::ssh_host).is_some();
        let distro = match &project.host {
            ProjectHost::Wsl { distro } => Some(distro.clone()),
            ProjectHost::Ssh { .. } => None,
            ProjectHost::Local => profile.and_then(axf_config::Profile::wsl_distro),
        };
        // Un proceso local informa de su directorio; uno de WSL o SSH no se ve.
        let cwd = match (&distro, remote) {
            (None, false) => session.cwd.clone().or_else(|| info.cwd.clone()),
            _ => info.cwd.clone().filter(|cwd| cwd.starts_with('/')),
        }
        .unwrap_or_else(|| {
            if project.host.is_remote() {
                axf_workspace::posix_text(&project.root)
            } else {
                project.root.to_string_lossy().into_owned()
            }
        });
        let job = (!remote && has_session_files(session.kind())).then(|| ResolveJob {
            kind: session.kind().clone(),
            cwd: cwd.clone(),
            started: session.process_start(),
            wsl: distro.map(|distro| {
                let home = self.resume.wsl_homes.get(&distro).cloned();
                (distro, home)
            }),
        });
        let agent = AgentResume {
            kind: session.kind().as_str().to_owned(),
            session_id: quick.or(known),
            cwd: Some(cwd),
        };
        Some((Arc::clone(&session.spec), agent, job))
    }

    /// Actualiza el agente recordado de cada pestaña viva y lanza las
    /// búsquedas de sesión que tocan. Se llama tras cada escaneo.
    pub(super) fn track_agents(&mut self, cx: &mut Context<'_, Self>) {
        if !self.config.agents.resume_on_restore {
            return;
        }
        let live: Vec<TabId> = self
            .workspace
            .tabs()
            .filter(|(_, tab)| self.terminal_view(tab.terminal_id).is_some())
            .map(|(tab, _)| tab)
            .collect();
        let mut changed = false;
        for tab in live {
            let Some((_, agent, job)) = self.agent_snapshot(tab) else {
                if self.resume.tracked.remove(&tab).is_some() {
                    self.resume.last_resolve.remove(&tab);
                    changed |= self.workspace.set_tab_agent(tab, None);
                }
                continue;
            };
            let Some(session_id) = alive_agent(self.agents.sessions(tab)).map(|s| s.id) else {
                continue;
            };
            if self.resume.tracked.insert(tab, session_id) != Some(session_id) {
                // Otra sesión runtime: lo resuelto antes no vale.
                self.resume.last_resolve.remove(&tab);
            }
            changed |= self.workspace.set_tab_agent(tab, Some(agent.clone()));
            let due = self
                .resume
                .last_resolve
                .get(&tab)
                .is_none_or(|at| at.elapsed() >= RESOLVE_EVERY);
            if let Some(job) = job.filter(|_| due) {
                self.resume.last_resolve.insert(tab, Instant::now());
                self.spawn_resolve(tab, session_id, job, cx);
            }
        }
        if changed {
            self.schedule_save(cx);
        }
    }

    fn spawn_resolve(
        &mut self,
        tab: TabId,
        session: AgentSessionId,
        job: ResolveJob,
        cx: &mut Context<'_, Self>,
    ) {
        let task = cx.background_executor().spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let resolved = task.await;
            let _ = this.update(cx, |model, cx| {
                model.apply_resolved(tab, session, resolved, cx)
            });
        })
        .detach();
    }

    fn apply_resolved(
        &mut self,
        tab: TabId,
        session: AgentSessionId,
        resolved: Resolved,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some((distro, home)) = resolved.wsl_home {
            self.resume.wsl_homes.insert(distro, home);
        }
        let Some(id) = resolved.session_id else {
            return;
        };
        if self.resume.tracked.get(&tab) != Some(&session) {
            return;
        }
        let Some(mut agent) = self
            .workspace
            .tab(tab)
            .and_then(|tab| tab.resume.agent.clone())
        else {
            return;
        };
        // El id reportado por el propio agente (OSC) manda sobre el de disco;
        // el de disco, sobre el del argv (una sesión reanudada puede bifurcar).
        let reported = alive_agent(self.agents.sessions(tab)).is_some_and(|session| {
            session
                .resume_session_id(None)
                .is_some_and(|id| session.spec.is_resumable_session_id(id))
        });
        if reported {
            return;
        }
        agent.session_id = Some(id);
        if self.workspace.set_tab_agent(tab, Some(agent)) {
            self.schedule_save(cx);
        }
    }

    /// Olvida el seguimiento de una pestaña cerrada o reiniciada.
    pub(super) fn forget_resume(&mut self, tab: TabId) {
        self.resume.tracked.remove(&tab);
        self.resume.last_resolve.remove(&tab);
        self.launched.remove(&tab);
    }
}
