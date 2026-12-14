//! Sincronización en segundo plano con el remoto: `fetch`, `pull` si la
//! rama va por detrás y `push` si va por delante (o `push -u` si aún no
//! tiene upstream).
//!
//! Nunca pide credenciales: `GIT_TERMINAL_PROMPT=0` y sin consola. Si el
//! remoto las necesita, falla con [`GitError::Auth`].

use crate::Repo;
use crate::cli::{self, GitError, QUERY_TIMEOUT, REMOTE_TIMEOUT};
use crate::status::{self, Branch};

/// Paso de la sincronización, para decir cuál falló.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStep {
    /// Leer el estado o los remotos.
    Prepare,
    /// `fetch --prune`.
    Fetch,
    /// `pull --no-edit`.
    Pull,
    /// `push` o `push -u`.
    Push,
}

impl SyncStep {
    /// Verbo para el aviso de error.
    pub fn label(self) -> &'static str {
        match self {
            Self::Prepare => "No se pudo preparar la sincronización",
            Self::Fetch => "Falló el fetch",
            Self::Pull => "Falló el pull",
            Self::Push => "Falló el push",
        }
    }
}

/// Resultado de una sincronización correcta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncOutcome {
    /// Commits que se trajeron.
    pub pulled: u32,
    /// Commits que se subieron.
    pub pushed: u32,
    /// Remoto en el que se publicó la rama (`push -u`), si no tenía upstream.
    pub published: Option<String>,
}

impl SyncOutcome {
    /// Texto del aviso.
    pub fn summary(&self) -> String {
        if let Some(remote) = &self.published {
            return format!("Rama publicada en {remote}");
        }
        match (self.pulled, self.pushed) {
            (0, 0) => "Ya estaba al día".into(),
            (pulled, pushed) => format!("Sincronizado: ↓{pulled} ↑{pushed}"),
        }
    }
}

/// Fallo de un paso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncError {
    /// Paso que falló.
    pub step: SyncStep,
    /// Motivo.
    pub error: GitError,
}

impl SyncError {
    fn at(step: SyncStep) -> impl FnOnce(GitError) -> Self {
        move |error| Self { step, error }
    }
}

/// Remoto donde publicar: `origin` si existe; si no, el único que haya.
pub fn pick_remote(remotes: &[String]) -> Option<&str> {
    remotes
        .iter()
        .find(|remote| remote.as_str() == "origin")
        .or_else(|| (remotes.len() == 1).then(|| &remotes[0]))
        .map(String::as_str)
}

/// Remotos configurados.
pub fn remotes(repo: &Repo) -> Result<Vec<String>, GitError> {
    cli::run_text(repo, &["remote"], QUERY_TIMEOUT).map(|text| {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn branch(repo: &Repo) -> Result<Branch, SyncError> {
    status::read(repo, QUERY_TIMEOUT)
        .map(|status| status.branch)
        .map_err(SyncError::at(SyncStep::Prepare))
}

fn not_ready(detail: String) -> SyncError {
    SyncError {
        step: SyncStep::Prepare,
        error: GitError::Failed(detail),
    }
}

fn remote_op(repo: &Repo, args: &[&str], step: SyncStep) -> Result<(), SyncError> {
    cli::run(repo, args, REMOTE_TIMEOUT)
        .map(|_| ())
        .map_err(SyncError::at(step))
}

/// Sincroniza la rama actual. Bloquea: llamar desde el executor de fondo.
pub fn run(repo: &Repo) -> Result<SyncOutcome, SyncError> {
    let remotes = remotes(repo).map_err(SyncError::at(SyncStep::Prepare))?;
    if remotes.is_empty() {
        return Err(not_ready("el repositorio no tiene remotos".into()));
    }
    let start = branch(repo)?;
    let Some(head) = start.head.clone() else {
        return Err(not_ready("HEAD está separado: cambia a una rama".into()));
    };
    if start.upstream.is_none() {
        let Some(remote) = pick_remote(&remotes).map(str::to_owned) else {
            return Err(not_ready(format!(
                "«{head}» no tiene upstream y hay varios remotos sin «origin»"
            )));
        };
        remote_op(repo, &["push", "-u", &remote, "HEAD"], SyncStep::Push)?;
        return Ok(SyncOutcome {
            published: Some(remote),
            ..SyncOutcome::default()
        });
    }
    remote_op(repo, &["fetch", "--prune"], SyncStep::Fetch)?;
    let fetched = branch(repo)?;
    let mut outcome = SyncOutcome::default();
    if fetched.behind > 0 {
        remote_op(repo, &["pull", "--no-edit"], SyncStep::Pull)?;
        outcome.pulled = fetched.behind;
    }
    let pulled = if outcome.pulled > 0 {
        branch(repo)?
    } else {
        fetched
    };
    if pulled.ahead > 0 {
        remote_op(repo, &["push"], SyncStep::Push)?;
        outcome.pushed = pulled.ahead;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn remote_choice() {
        assert_eq!(pick_remote(&names(&["up", "origin"])), Some("origin"));
        assert_eq!(pick_remote(&names(&["up"])), Some("up"));
        assert_eq!(pick_remote(&names(&["a", "b"])), None);
        assert_eq!(pick_remote(&[]), None);
    }

    /// `git args…` en `dir` para preparar los repos del test.
    fn sh(dir: &std::path::Path, args: &[&str]) -> bool {
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .is_ok_and(|out| out.status.success())
    }

    fn local(root: &std::path::Path) -> Repo {
        Repo::Local {
            git: "git".into(),
            root: root.to_path_buf(),
        }
    }

    #[test]
    fn publishes_pulls_and_pushes_against_a_bare_remote() {
        let base = std::env::temp_dir().join(format!("axf-git-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (remote, a, b) = (base.join("remote.git"), base.join("a"), base.join("b"));
        if std::fs::create_dir_all(&base).is_err() || !sh(&base, &["init", "--bare", "remote.git"])
        {
            // Sin git en el sistema no hay nada que probar.
            return;
        }
        let remote_url = remote.to_string_lossy().into_owned();
        assert!(sh(&base, &["init", "a"]));
        assert!(sh(&a, &["remote", "add", "origin", &remote_url]));
        assert!(sh(&a, &["commit", "--allow-empty", "-m", "uno"]));

        // Sin upstream: push -u.
        let outcome = run(&local(&a)).expect("publica");
        assert_eq!(outcome.published.as_deref(), Some("origin"));

        // Otro clon sube un commit: `a` va por detrás y lo trae.
        assert!(sh(&base, &["clone", &remote_url, "b"]));
        assert!(sh(&b, &["commit", "--allow-empty", "-m", "dos"]));
        assert!(sh(&b, &["push"]));
        let outcome = run(&local(&a)).expect("trae");
        assert_eq!((outcome.pulled, outcome.pushed), (1, 0));

        // Un commit local: va por delante y lo sube.
        assert!(sh(&a, &["commit", "--allow-empty", "-m", "tres"]));
        let outcome = run(&local(&a)).expect("sube");
        assert_eq!((outcome.pulled, outcome.pushed), (0, 1));
        assert_eq!(
            run(&local(&a)).expect("al día").summary(),
            "Ya estaba al día"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn summaries() {
        assert_eq!(SyncOutcome::default().summary(), "Ya estaba al día");
        let outcome = SyncOutcome {
            pulled: 2,
            pushed: 1,
            published: None,
        };
        assert_eq!(outcome.summary(), "Sincronizado: ↓2 ↑1");
        let published = SyncOutcome {
            published: Some("origin".into()),
            ..SyncOutcome::default()
        };
        assert_eq!(published.summary(), "Rama publicada en origin");
    }
}
