//! Git de Axfterm, sin GPUI.
//!
//! - [`Repo`]: dónde corre `git` (local o dentro de una distro WSL).
//! - [`cli`]: ejecución sin ventana y con timeout, y errores accionables.
//! - [`discover`]: raíz del repo, prefijo del proyecto y carpeta `.git`.
//! - [`status`]: `status --porcelain=v2 -z --branch` y grupos del panel.
//! - [`numstat`]: `diff --numstat -z` (líneas añadidas y quitadas).
//! - [`worktree`]: `worktree list --porcelain`.
//! - [`snapshot`]: qué ha tocado un agente desde que empezó.
//! - [`branches`]: ramas locales y remotas, validación de nombres.
//! - [`sync`]: `fetch`, `pull` y `push` en segundo plano.
//! - [`emoji`]: códigos gitmoji (`:bug:`) a emoji en los mensajes.
//! - [`log`]: historial con padres y refs, y archivos de cada commit.
//! - [`remote_web`]: página web del remoto (abrir un commit en GitHub…).
//! - [`graph`]: disposición en carriles del grafo de commits.
//! - [`conventional`]: mensajes de commit Conventional Commits 1.0.0.
//! - [`ops`]: argv de cada orden (preparar, quitar, descartar, commit…).
//! - [`watch`]: vigilancia de `.git` y del árbol de trabajo (solo local).
//!
//! Todo lo que lanza procesos bloquea: se llama desde el executor de fondo,
//! nunca desde el hilo de UI.

pub mod branches;
pub mod cli;
pub mod conventional;
pub mod discover;
pub mod emoji;
pub mod graph;
pub mod log;
pub mod numstat;
pub mod ops;
pub mod remote_web;
mod repo;
pub mod snapshot;
pub mod status;
pub mod sync;
pub mod watch;
pub mod worktree;

pub use branches::BranchRef;
pub use cli::GitError;
pub use conventional::{ConventionalCommit, Footer};
pub use discover::RepoInfo;
pub use graph::{Edge, GraphRow, Half};
pub use log::{Commit, CommitDetails, CommitFile, LogScope, RefKind, RefLabel, ShortStat};
pub use numstat::{LineStat, NumStat};
pub use ops::Remote;
pub use remote_web::WebRemote;
pub use repo::Repo;
pub use snapshot::{Baseline, Touched};
pub use status::{
    Badge, Branch, Change, ChangeSummary, Decorations, FileStatus, Group, Status, StatusKind,
};
pub use sync::{SyncError, SyncOutcome, SyncStep};
pub use watch::{GitWatcher, WatchError};
pub use worktree::Worktree;
