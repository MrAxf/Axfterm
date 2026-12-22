//! «¿Qué ha tocado el agente?».
//!
//! A cada agente vivo se le sigue por turnos. En reposo se guarda una foto
//! del árbol de trabajo (`axf_git::snapshot`) y se renueva si algo cambia:
//! eso lo hizo el usuario. Mientras trabaja, lo que cambia respecto a esa
//! foto es suyo; se recalcula con cada lectura del repo y una última vez al
//! parar. La tarjeta acumula las rutas de todos los turnos, y sus líneas se
//! cuentan desde el primero. Nada de esto se guarda en la sesión.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use axf_agents::{AgentSessionId, AgentState};
use axf_git::cli::{COLD_TIMEOUT, QUERY_TIMEOUT};
use axf_git::{Baseline, GitError, LineStat, Repo, RepoInfo, Touched, snapshot};
use axf_ui::gpui::{Context, Task};
use axf_workspace::{ProjectId, TabId};

use crate::model::AppModel;

/// Espera antes de renovar la foto en reposo: si el cambio era el arranque
/// de un turno que aún no se ha detectado, da tiempo a enterarse.
const SETTLE: Duration = Duration::from_secs(3);

/// Lo que tocó el agente de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentChanges {
    pub(crate) project: ProjectId,
    pub(crate) info: RepoInfo,
    pub(crate) touched: Touched,
}

impl AgentChanges {
    /// Total de líneas.
    pub(crate) fn total(&self) -> LineStat {
        self.touched.total()
    }

    /// Archivos tocados.
    pub(crate) fn files(&self) -> usize {
        self.touched.files.len()
    }
}

/// Seguimiento del agente de una pestaña.
#[derive(Debug)]
struct Track {
    project: ProjectId,
    /// Sesiones de agente de la pestaña: si cambian todas, es otro agente.
    agents: Vec<AgentSessionId>,
    /// Foto del primer turno: desde ella se cuentan las líneas.
    session: Option<Arc<Baseline>>,
    /// Última foto en reposo: desde ella se mide el turno.
    photo: Option<Arc<Baseline>>,
    /// Rutas tocadas en todos los turnos.
    known: BTreeSet<String>,
    /// El agente trabajaba en la última reconciliación.
    working: bool,
    /// Turno abierto: empezó y aún no se ha hecho su última medida.
    turn: bool,
    /// El agente ya no está: tras cerrar el turno se olvida.
    ended: bool,
    /// El repo cambió desde la última medida.
    dirty: bool,
    /// El último trabajo falló: se espera a la próxima lectura del repo.
    failed: bool,
    task: Option<Task<()>>,
}

/// Trabajo en segundo plano que toca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    /// Hacer la primera foto.
    Capture,
    /// Medir el turno en curso.
    Measure,
    /// Última medida del turno y foto nueva para el siguiente.
    Close,
    /// En reposo: esperar y, si algo cambió, renovar la foto.
    Settle,
}

/// Lo que deja un trabajo.
#[derive(Default)]
struct Outcome {
    photo: Option<Baseline>,
    touched: Option<(BTreeSet<String>, Touched)>,
}

impl Track {
    fn new(project: ProjectId, agents: Vec<AgentSessionId>) -> Self {
        Self {
            project,
            agents,
            session: None,
            photo: None,
            known: BTreeSet::new(),
            working: false,
            turn: false,
            ended: false,
            dirty: false,
            failed: false,
            task: None,
        }
    }

    /// Estado del agente en esta reconciliación.
    fn observe(&mut self, working: bool, ended: bool) {
        self.working = working;
        self.ended = ended;
        if working && !self.turn {
            self.turn = true;
            self.open_session();
        }
    }

    /// El primer turno fija la foto desde la que se cuentan las líneas.
    fn open_session(&mut self) {
        if self.turn && self.session.is_none() {
            self.session = self.photo.clone();
        }
    }

    /// Qué toca ahora (`None`: nada, o ya hay algo en marcha).
    fn next(&self) -> Option<Job> {
        if self.task.is_some() || self.failed {
            return None;
        }
        if self.photo.is_none() {
            return (!self.ended).then_some(Job::Capture);
        }
        match (self.turn, self.working) {
            (true, false) => Some(Job::Close),
            (true, true) => self.dirty.then_some(Job::Measure),
            (false, _) => (self.dirty && !self.ended).then_some(Job::Settle),
        }
    }

    /// Ya no queda nada que hacer con un agente que se fue.
    fn finished(&self) -> bool {
        self.ended && self.task.is_none() && self.next().is_none()
    }

    /// Guarda la foto nueva y devuelve la que sustituye. Si entretanto
    /// empezó otro turno, la nueva podría incluir ya cambios suyos: se
    /// descarta y se sigue midiendo desde la anterior.
    fn adopt(&mut self, photo: Baseline) -> Option<Arc<Baseline>> {
        let photo = Arc::new(photo);
        if self.photo.is_some() && self.working {
            return Some(photo);
        }
        let old = self.photo.replace(photo);
        self.open_session();
        old
    }
}

/// Seguimiento y resultados por pestaña.
#[derive(Debug, Default)]
pub(super) struct AgentTracker {
    tracks: HashMap<TabId, Track>,
    changes: HashMap<TabId, AgentChanges>,
}

/// Hace `job` sobre el repo. Bloquea.
fn perform(
    job: Job,
    repo: &Repo,
    photo: Option<&Arc<Baseline>>,
    session: Option<&Arc<Baseline>>,
    mut known: BTreeSet<String>,
    renew: bool,
) -> Result<Outcome, GitError> {
    let Some(photo) = photo else {
        return Ok(Outcome {
            photo: Some(snapshot::capture(repo, COLD_TIMEOUT)?),
            touched: None,
        });
    };
    let recent = snapshot::touched(repo, photo, QUERY_TIMEOUT)?;
    let moved = !recent.is_empty();
    if job != Job::Settle {
        known.extend(recent.paths());
    }
    let touched = match session {
        Some(session) => {
            let all = if Arc::ptr_eq(session, photo) {
                recent
            } else {
                snapshot::touched(repo, session, QUERY_TIMEOUT)?
            };
            let touched = all.restricted(&known);
            Some((known, touched))
        }
        None => None,
    };
    let photo = if job != Job::Measure && moved && renew {
        Some(snapshot::capture(repo, QUERY_TIMEOUT)?)
    } else {
        None
    };
    Ok(Outcome { photo, touched })
}

/// `true` si el estado cuenta como «trabajando».
fn is_active(state: Option<AgentState>) -> bool {
    matches!(
        state,
        Some(AgentState::Working | AgentState::NeedsAttention)
    )
}

impl AppModel {
    /// Lo que tocó el agente de `tab`, si se sabe y no está vacío.
    pub(crate) fn agent_changes(&self, tab: TabId) -> Option<&AgentChanges> {
        self.git
            .agents
            .changes
            .get(&tab)
            .filter(|changes| !changes.touched.is_empty())
    }

    /// Studio: lo que «tocó» el agente sembrado de `tab`.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_agent_changes(
        &mut self,
        tab: TabId,
        project: ProjectId,
        root: &std::path::Path,
    ) {
        let top = root.to_string_lossy().replace('\\', "/");
        let stat = |added, removed| Some(LineStat { added, removed });
        self.git.agents.changes.insert(
            tab,
            AgentChanges {
                project,
                info: RepoInfo {
                    git_dir: format!("{top}/.git"),
                    top,
                    prefix: String::new(),
                },
                touched: Touched {
                    files: vec![
                        ("docs/notas.md".into(), stat(3, 0)),
                        ("src/lib.rs".into(), stat(6, 1)),
                    ],
                },
            },
        );
    }

    /// Pide a la ventana abrir el panel Git filtrado a lo que tocó el agente.
    pub(crate) fn show_agent_changes(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        if self.agent_changes(tab).is_some() {
            cx.emit(crate::model::ModelEvent::ShowAgentChanges(tab));
        }
    }

    /// Sigue el estado del agente de `tab` tras cada reconciliación.
    pub(in crate::model) fn track_agent_git(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        let alive: Vec<AgentSessionId> = self
            .agents
            .sessions(tab)
            .iter()
            .filter(|session| session.state != AgentState::Stopped)
            .map(|session| session.id)
            .collect();
        let project = self.workspace.tab(tab).map(|tab| tab.project_id);
        let working = is_active(self.agents.state(tab));
        // Otro agente, u otro proyecto: se empieza de cero.
        let stale = self.git.agents.tracks.get(&tab).is_some_and(|track| {
            Some(track.project) != project
                || (!alive.is_empty() && !track.agents.iter().any(|id| alive.contains(id)))
        });
        if stale && let Some(track) = self.git.agents.tracks.remove(&tab) {
            release([track.photo, track.session], cx);
        }
        if alive.is_empty() {
            if let Some(track) = self.git.agents.tracks.get_mut(&tab) {
                track.observe(false, true);
                self.pump_agent_git(tab, cx);
            }
            return;
        }
        let Some(project) = project else {
            return;
        };
        if !self.git.agents.tracks.contains_key(&tab) {
            if self.git_repo(project).is_none() {
                return;
            }
            // Lo que se ve es del agente anterior.
            if self.git.agents.changes.remove(&tab).is_some() {
                cx.notify();
            }
            self.git
                .agents
                .tracks
                .insert(tab, Track::new(project, alive.clone()));
        }
        if let Some(track) = self.git.agents.tracks.get_mut(&tab) {
            track.agents = alive;
            track.observe(working, false);
        }
        self.pump_agent_git(tab, cx);
    }

    /// Se ha releído el repo de `project`: puede haber cambios de sus
    /// agentes. `status` dice si cambió la lista de archivos; en WSL, que se
    /// sondea, sin eso no se molesta a los que están en reposo.
    pub(super) fn agent_git_read(
        &mut self,
        project: ProjectId,
        status: bool,
        local: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let mut tabs = Vec::new();
        for (tab, track) in &mut self.git.agents.tracks {
            if track.project == project {
                track.failed = false;
                track.dirty |= local || status || track.turn;
                tabs.push(*tab);
            }
        }
        for tab in tabs {
            self.pump_agent_git(tab, cx);
        }
    }

    /// Lanza el trabajo que toque en `tab`; al acabar, vuelve a mirar.
    fn pump_agent_git(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        let Some(track) = self.git.agents.tracks.get(&tab) else {
            return;
        };
        let (project, job) = (track.project, track.next());
        let repo = job.and_then(|_| self.git_repo(project));
        if track.finished() || (job.is_some() && repo.is_none()) {
            if let Some(track) = self.git.agents.tracks.remove(&tab) {
                release([track.photo, track.session], cx);
            }
            return;
        }
        let (Some(job), Some(repo)) = (job, repo) else {
            return;
        };
        let Some(track) = self.git.agents.tracks.get_mut(&tab) else {
            return;
        };
        track.task = Some(cx.spawn(async move |this, cx| {
            if job == Job::Settle {
                cx.background_executor().timer(SETTLE).await;
            }
            let input = this.update(cx, |model, _| {
                let track = model.git.agents.tracks.get_mut(&tab)?;
                if job == Job::Settle && track.turn {
                    // Empezó un turno durante la espera: el cambio es suyo.
                    track.task = None;
                    return None;
                }
                track.dirty = false;
                Some((
                    track.photo.clone(),
                    track.session.clone(),
                    track.known.clone(),
                    !track.ended,
                ))
            });
            let result = match input {
                Ok(Some((photo, session, known, renew))) => Some(
                    cx.background_executor()
                        .spawn(async move {
                            perform(job, &repo, photo.as_ref(), session.as_ref(), known, renew)
                        })
                        .await,
                ),
                Ok(None) => None,
                Err(_) => return,
            };
            this.update(cx, |model, cx| {
                if let Some(result) = result {
                    model.finish_agent_git(tab, job, result, cx);
                }
                model.pump_agent_git(tab, cx);
            })
            .ok();
        }));
    }

    fn finish_agent_git(
        &mut self,
        tab: TabId,
        job: Job,
        result: Result<Outcome, GitError>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(track) = self.git.agents.tracks.get_mut(&tab) else {
            return;
        };
        track.task = None;
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::debug!("cambios del agente: {error}");
                track.failed = true;
                track.dirty = true;
                return;
            }
        };
        if job == Job::Close && !track.working {
            track.turn = false;
        }
        if let Some(photo) = outcome.photo {
            let old = track.adopt(photo);
            release([old], cx);
        }
        let Some((known, touched)) = outcome.touched else {
            return;
        };
        track.known = known;
        let Some(info) = track.session.as_ref().map(|session| session.info.clone()) else {
            return;
        };
        let changes = AgentChanges {
            project: track.project,
            info,
            touched,
        };
        if self.git.agents.changes.get(&tab) != Some(&changes) {
            self.git.agents.changes.insert(tab, changes);
            cx.notify();
        }
    }

    /// Olvida fotos y resultados de pestañas cerradas.
    pub(super) fn prune_agent_git(&mut self, cx: &mut Context<'_, Self>) {
        let live: HashSet<TabId> = self.workspace.tabs().map(|(id, _)| id).collect();
        let tracker = &mut self.git.agents;
        tracker.changes.retain(|tab, _| live.contains(tab));
        let gone: Vec<TabId> = tracker
            .tracks
            .keys()
            .filter(|tab| !live.contains(tab))
            .copied()
            .collect();
        for tab in gone {
            if let Some(track) = tracker.tracks.remove(&tab) {
                release([track.photo, track.session], cx);
            }
        }
    }
}

/// Suelta fotos fuera del hilo de UI: al soltarse borran su archivo.
fn release<const N: usize>(photos: [Option<Arc<Baseline>>; N], cx: &Context<'_, AppModel>) {
    if photos.iter().any(Option::is_some) {
        cx.background_executor()
            .spawn(async move { drop(photos) })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repo temporal con `a.txt` confirmado.
    struct Fixture {
        root: std::path::PathBuf,
        repo: Repo,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("axf-agente-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("carpeta temporal");
            let repo = Repo::Local {
                git: "git".into(),
                root: root.clone(),
            };
            let fixture = Self { root, repo };
            fixture.write("a.txt", "uno\n");
            fixture.git(&["init", "-q"]);
            fixture.git(&["add", "-A"]);
            fixture.git(&[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "x",
            ]);
            fixture
        }

        fn git(&self, args: &[&str]) {
            axf_git::cli::run(&self.repo, args, COLD_TIMEOUT).expect("git");
        }

        fn write(&self, path: &str, text: &str) {
            std::fs::write(self.root.join(path), text).expect("archivo");
        }

        /// Hace el trabajo que pide `track`, como el modelo. Devuelve cuál.
        fn pump(&self, track: &mut Track) -> Option<(Job, Option<Touched>)> {
            let job = track.next()?;
            track.dirty = false;
            let outcome = perform(
                job,
                &self.repo,
                track.photo.as_ref(),
                track.session.as_ref(),
                track.known.clone(),
                !track.ended,
            )
            .expect("git");
            if job == Job::Close && !track.working {
                track.turn = false;
            }
            if let Some(photo) = outcome.photo {
                track.adopt(photo);
            }
            let touched = outcome.touched.map(|(known, touched)| {
                track.known = known;
                touched
            });
            Some((job, touched))
        }
    }

    fn track() -> Track {
        Track::new(ProjectId::new(1), Vec::new())
    }

    fn paths(result: Option<(Job, Option<Touched>)>) -> Vec<String> {
        let touched = result.and_then(|(_, touched)| touched);
        touched.map_or_else(Vec::new, |touched| touched.paths().into_iter().collect())
    }

    #[test]
    fn only_what_changes_during_a_turn_is_the_agents() {
        let fixture = Fixture::new("turnos");
        let mut track = track();
        track.observe(false, false);
        assert_eq!(
            fixture.pump(&mut track).map(|(job, _)| job),
            Some(Job::Capture)
        );
        assert_eq!(track.next(), None);

        // En reposo escribe el usuario: se renueva la foto.
        fixture.write("usuario.txt", "mío\n");
        track.dirty = true;
        assert_eq!(
            fixture.pump(&mut track).map(|(job, _)| job),
            Some(Job::Settle)
        );

        // Trabaja el agente.
        track.observe(true, false);
        fixture.write("a.txt", "uno\ndos\n");
        track.dirty = true;
        assert_eq!(track.next(), Some(Job::Measure));
        assert_eq!(paths(fixture.pump(&mut track)), ["a.txt"]);

        // Para: última medida, aunque nadie avise de más cambios.
        fixture.write("nuevo.txt", "x\n");
        track.observe(false, false);
        assert_eq!(track.next(), Some(Job::Close));
        assert_eq!(paths(fixture.pump(&mut track)), ["a.txt", "nuevo.txt"]);
        assert_eq!(track.next(), None);

        // Entre turnos vuelve a escribir el usuario; el turno siguiente
        // suma lo suyo a lo del primero.
        fixture.write("usuario2.txt", "mío\n");
        track.dirty = true;
        assert_eq!(
            fixture.pump(&mut track).map(|(job, _)| job),
            Some(Job::Settle)
        );
        track.observe(true, false);
        fixture.write("otro.txt", "x\n");
        track.observe(false, false);
        assert_eq!(
            paths(fixture.pump(&mut track)),
            ["a.txt", "nuevo.txt", "otro.txt"]
        );
    }

    #[test]
    fn an_agent_that_leaves_closes_its_turn_first() {
        let fixture = Fixture::new("salida");
        let mut track = track();
        track.observe(false, false);
        fixture.pump(&mut track);
        track.observe(true, false);
        fixture.write("a.txt", "dos\n");
        track.observe(false, true);
        assert!(!track.finished());
        assert_eq!(paths(fixture.pump(&mut track)), ["a.txt"]);
        assert!(track.finished());
    }

    #[test]
    fn a_photo_taken_as_a_turn_starts_is_not_adopted() {
        let fixture = Fixture::new("carrera");
        let mut track = track();
        track.observe(false, false);
        fixture.pump(&mut track);
        let first = track.photo.clone().expect("primera foto");
        // Se hacía la foto nueva cuando empezó el turno: puede incluir ya
        // cambios del agente.
        let late = snapshot::capture(&fixture.repo, COLD_TIMEOUT).expect("foto");
        track.observe(true, false);
        track.adopt(late);
        assert!(
            track
                .photo
                .as_ref()
                .is_some_and(|photo| Arc::ptr_eq(photo, &first))
        );
        assert!(
            track
                .session
                .as_ref()
                .is_some_and(|photo| Arc::ptr_eq(photo, &first))
        );
    }

    #[test]
    fn a_failure_waits_for_the_next_read() {
        let mut track = track();
        track.failed = true;
        assert_eq!(track.next(), None);
        track.failed = false;
        assert_eq!(track.next(), Some(Job::Capture));
        // Un agente que se va sin foto no deja nada que hacer.
        track.observe(false, true);
        assert!(track.finished());
    }

    #[test]
    fn working_and_attention_count_as_active() {
        assert!(is_active(Some(AgentState::Working)));
        assert!(is_active(Some(AgentState::NeedsAttention)));
        assert!(!is_active(Some(AgentState::Idle)));
        assert!(!is_active(Some(AgentState::Finished)));
        assert!(!is_active(None));
    }
}
