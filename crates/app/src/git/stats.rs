//! Líneas `+/−` de cada archivo: el índice, el árbol de trabajo y los
//! archivos sin seguimiento. Se leen en segundo plano, solo con la sección
//! a la vista, tras cada lectura del estado (un archivo ya modificado puede
//! cambiar más sin que cambie la lista).

use axf_git::cli::QUERY_TIMEOUT;
use axf_git::{FileStatus, GitError, Group, LineStat, NumStat, StatusKind, numstat};
use axf_ui::gpui::{Context, Task};

use super::GitView;

/// Líneas leídas y lectura en curso.
#[derive(Default)]
pub(super) struct Stats {
    staged: NumStat,
    worktree: NumStat,
    task: Option<Task<()>>,
    /// Hubo otro cambio con una lectura en curso: se relee al acabar.
    stale: bool,
}

impl Stats {
    /// Líneas de `file` en `group`.
    pub(super) fn of(&self, group: Group, file: &FileStatus) -> Option<LineStat> {
        let stats = match group {
            Group::Staged => &self.staged,
            Group::Conflicts | Group::Changes => &self.worktree,
        };
        stats.get(&file.path).copied().flatten()
    }

    /// Aún no se ha leído nada ni se está leyendo.
    pub(super) fn is_unread(&self) -> bool {
        self.task.is_none() && self.staged.is_empty() && self.worktree.is_empty()
    }
}

impl GitView {
    /// Relee las líneas; si ya se están leyendo, lo repite al acabar en vez
    /// de cancelar (con cambios seguidos no terminaría nunca).
    pub(super) fn request_stats(&mut self, cx: &mut Context<'_, Self>) {
        if self.stats.task.is_some() {
            self.stats.stale = true;
            return;
        }
        let Some(project) = self.project else {
            return;
        };
        let source = self.model.read(cx).git(project).and_then(|state| {
            let status = state.status.clone()?;
            Some((state.repo().clone(), state.info.clone(), status))
        });
        let Some((repo, info, status)) = source else {
            return;
        };
        self.stats.stale = false;
        self.stats.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let staged = numstat::read(&repo, true, QUERY_TIMEOUT)?;
                    let mut worktree = numstat::read(&repo, false, QUERY_TIMEOUT)?;
                    if let Some(info) = info {
                        let new = status
                            .files
                            .iter()
                            .filter(|file| file.kind == StatusKind::Untracked)
                            .filter(|file| !file.is_nested_repo())
                            .map(|file| file.path.as_str());
                        worktree.extend(numstat::read_new(&repo, &info, new));
                    }
                    Ok::<_, GitError>((staged, worktree))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.project != Some(project) {
                    return;
                }
                this.stats.task = None;
                match result {
                    Ok((staged, worktree)) => {
                        if this.stats.staged != staged || this.stats.worktree != worktree {
                            this.stats.staged = staged;
                            this.stats.worktree = worktree;
                            this.count_shown();
                            cx.notify();
                        }
                    }
                    Err(error) => tracing::debug!("sin numstat: {error}"),
                }
                if this.stats.stale && this.active {
                    this.request_stats(cx);
                }
            })
            .ok();
        }));
    }
}
