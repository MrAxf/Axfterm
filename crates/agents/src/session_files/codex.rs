//! Codex: `~/.codex/sessions/AAAA/MM/DD/rollout-<fecha>-<uuid>.jsonl`.
//!
//! La primera línea es un `session_meta` con `payload.id` y `payload.cwd`.
//! Las carpetas van por fecha local; se recorren los días (UTC, con un día
//! de margen a cada lado) desde el arranque del proceso hasta hoy.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::{SessionFile, SessionRoots, file_times, same_path};
use crate::registry::SessionIdFormat;

/// Tope de días recorridos hacia atrás (un agente abierto mucho tiempo).
const MAX_DAYS: u64 = 31;
/// Tope de bytes de la primera línea (trae las instrucciones base).
const MAX_META_BYTES: u64 = 1024 * 1024;
const DAY: u64 = 86_400;

#[derive(Deserialize)]
struct Meta {
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    id: String,
    cwd: String,
}

pub(super) fn list(roots: &SessionRoots, cwd: &str, since: SystemTime) -> Vec<SessionFile> {
    let Some(base) = base_dir(roots) else {
        return Vec::new();
    };
    let sessions = base.join("sessions");
    day_dirs(&sessions, since, SystemTime::now())
        .into_iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.starts_with("rollout-") || !name.ends_with(".jsonl") {
                return None;
            }
            let (created, modified) = file_times(&entry.metadata().ok()?)?;
            if modified < since {
                return None;
            }
            let meta = read_meta(&path)?;
            if meta.kind != "session_meta"
                || !SessionIdFormat::Uuid.accepts(&meta.payload.id)
                || !same_path(&meta.payload.cwd, cwd)
            {
                return None;
            }
            Some(SessionFile {
                id: meta.payload.id,
                created,
                modified,
            })
        })
        .collect()
}

fn base_dir(roots: &SessionRoots) -> Option<PathBuf> {
    roots
        .codex_home
        .clone()
        .or_else(|| roots.home.as_ref().map(|home| home.join(".codex")))
}

fn read_meta(path: &Path) -> Option<Meta> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(MAX_META_BYTES));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    serde_json::from_str(line.trim()).ok()
}

/// Carpetas `AAAA/MM/DD` entre `since` y `now`, con un día de margen.
pub(super) fn day_dirs(sessions: &Path, since: SystemTime, now: SystemTime) -> Vec<PathBuf> {
    let days = |time: SystemTime| {
        time.duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs()
            / DAY
    };
    let last = days(now) + 1;
    let first = days(since)
        .saturating_sub(1)
        .max(last.saturating_sub(MAX_DAYS));
    (first..=last)
        .map(|day| {
            let (year, month, day) = civil_from_days(day);
            sessions
                .join(format!("{year:04}"))
                .join(format!("{month:02}"))
                .join(format!("{day:02}"))
        })
        .collect()
}

/// Fecha civil (proléptica gregoriana) de un día contado desde 1970-01-01.
/// Algoritmo de Howard Hinnant.
pub(super) fn civil_from_days(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}
