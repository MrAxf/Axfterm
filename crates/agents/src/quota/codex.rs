//! Cuota de Codex: el último `rate_limits` de sus ficheros de sesión
//! (`$CODEX_HOME/sessions/AAAA/MM/DD/rollout-*.jsonl`, por defecto
//! `~/.codex`). Se leen solo las colas de los ficheros más recientes.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::{Quota, QuotaPaths};

/// Bytes finales que se leen de cada fichero.
const TAIL_BYTES: u64 = 256 * 1024;
/// Ficheros recientes que se miran antes de rendirse.
const MAX_FILES: usize = 8;

#[derive(Deserialize)]
struct Line {
    payload: Option<Payload>,
}

#[derive(Deserialize)]
struct Payload {
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    primary: Option<Window>,
    secondary: Option<Window>,
}

#[derive(Deserialize)]
struct Window {
    used_percent: f64,
    window_minutes: Option<u64>,
    resets_at: Option<u64>,
}

pub(super) fn read(paths: &QuotaPaths, now: SystemTime) -> Option<Quota> {
    let root = paths
        .codex_home
        .clone()
        .or_else(|| paths.home.as_ref().map(|home| home.join(".codex")))?;
    recent_rollouts(&root.join("sessions"))
        .into_iter()
        .find_map(|file| last_rate_limits(&file))
        .and_then(|limits| quota_from(limits, now))
}

/// Ficheros `rollout-*.jsonl` más recientes primero, recorriendo las
/// carpetas de fecha en orden descendente.
fn recent_rollouts(sessions: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for year in sorted_desc(sessions, true) {
        for month in sorted_desc(&year, true) {
            for day in sorted_desc(&month, true) {
                for file in sorted_desc(&day, false) {
                    let is_rollout =
                        file.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with("rollout-") && name.ends_with(".jsonl")
                            });
                    if is_rollout {
                        files.push(file);
                        if files.len() >= MAX_FILES {
                            return files;
                        }
                    }
                }
            }
        }
    }
    files
}

/// Entradas de `dir` (carpetas o ficheros) ordenadas por nombre descendente.
/// Los nombres llevan la fecha, así que el orden léxico es cronológico.
fn sorted_desc(dir: &Path, dirs: bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir() == dirs))
        .map(|entry| entry.path())
        .collect();
    paths.sort_unstable_by(|a, b| b.cmp(a));
    paths
}

/// Último `rate_limits` de la cola del fichero.
fn last_rate_limits(file: &Path) -> Option<RateLimits> {
    let mut handle = File::open(file).ok()?;
    let len = handle.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    handle.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    handle.take(TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    parse_last(&text)
}

fn parse_last(text: &str) -> Option<RateLimits> {
    text.lines()
        .rev()
        .filter(|line| line.contains("\"rate_limits\""))
        .find_map(|line| {
            serde_json::from_str::<Line>(line)
                .ok()?
                .payload?
                .rate_limits
                .filter(|limits| limits.primary.is_some() || limits.secondary.is_some())
        })
}

/// La ventana vigente más consumida. Las ventanas ya reiniciadas se
/// descartan: su porcentaje no dice nada del consumo actual.
fn quota_from(limits: RateLimits, now: SystemTime) -> Option<Quota> {
    [limits.primary, limits.secondary]
        .into_iter()
        .flatten()
        .filter_map(|window| {
            let resets_at = window
                .resets_at
                .map(|secs| UNIX_EPOCH + Duration::from_secs(secs));
            if resets_at.is_some_and(|at| at <= now) {
                return None;
            }
            Some(Quota {
                used: (window.used_percent / 100.0).clamp(0.0, 1.0) as f32,
                window_minutes: window.window_minutes,
                resets_at,
            })
        })
        .max_by(|a, b| a.used.total_cmp(&b.used))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/codex");

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn paths() -> QuotaPaths {
        QuotaPaths {
            home: None,
            codex_home: Some(PathBuf::from(FIXTURES)),
        }
    }

    #[test]
    fn reads_latest_rate_limits_of_newest_session() {
        let quota = read(&paths(), at(1_700_000_000)).expect("cuota");
        // El fichero más nuevo no tiene `rate_limits`: se usa el anterior, y
        // de él la última línea (87 %) y la ventana más consumida.
        assert!((quota.used - 0.87).abs() < 1e-6);
        assert_eq!(quota.window_minutes, Some(300));
        assert_eq!(quota.resets_at, Some(at(1_800_000_000)));
    }

    #[test]
    fn expired_windows_are_ignored() {
        assert_eq!(read(&paths(), at(1_900_000_000)), None);
    }

    #[test]
    fn missing_home_or_folder_gives_none() {
        assert_eq!(read(&QuotaPaths::default(), at(0)), None);
        let nowhere = QuotaPaths {
            home: Some(PathBuf::from(FIXTURES).join("no-existe")),
            codex_home: None,
        };
        assert_eq!(read(&nowhere, at(0)), None);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let text = concat!(
            "{\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":12.0}}}}\n",
            "{\"payload\":{\"rate_limits\": roto\n",
        );
        let limits = parse_last(text).expect("línea válida anterior");
        let quota = quota_from(limits, at(0)).expect("cuota");
        assert!((quota.used - 0.12).abs() < 1e-6);
        assert_eq!(quota.resets_at, None);
    }
}
