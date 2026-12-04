//! Claude Code: `~/.claude/projects/<cwd codificado>/<uuid>.jsonl`.
//!
//! El nombre de la carpeta es el cwd con todo carácter que no sea ASCII
//! alfanumérico sustituido por `-` (`C:\Proyectos\app` → `C--Proyectos-app`).
//! El nombre del fichero es el id de la sesión.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{SessionFile, SessionRoots, file_times};
use crate::registry::SessionIdFormat;

/// Tope de lectura al buscar un mensaje del usuario en una sesión.
const MAX_SCAN_BYTES: u64 = 8 * 1024 * 1024;

pub(super) fn list(roots: &SessionRoots, cwd: &str, since: SystemTime) -> Vec<SessionFile> {
    let Some(base) = base_dir(roots) else {
        return Vec::new();
    };
    let dir = base.join("projects").join(encode_cwd(cwd));
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_owned();
            if !SessionIdFormat::Uuid.accepts(&id) {
                return None;
            }
            let (created, modified) = file_times(&entry.metadata().ok()?)?;
            if modified < since || !has_user_message(&path) {
                return None;
            }
            Some(SessionFile {
                id,
                created,
                modified,
            })
        })
        .collect()
}

fn base_dir(roots: &SessionRoots) -> Option<PathBuf> {
    roots
        .claude_dir
        .clone()
        .or_else(|| roots.home.as_ref().map(|home| home.join(".claude")))
}

/// Carpeta de proyecto que Claude usa para `cwd`.
pub(super) fn encode_cwd(cwd: &str) -> String {
    let trimmed = cwd.trim();
    let trimmed = match trimmed.trim_end_matches(['\\', '/']) {
        // La raíz (`/`, `C:\`) conserva su separador.
        "" => trimmed,
        rest if rest.ends_with(':') => trimmed,
        rest => rest,
    };
    trimmed
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect()
}

/// Una sesión sin mensajes del usuario no se puede reanudar: Claude la crea
/// al arrancar aunque no haya conversación.
fn has_user_message(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(std::io::Read::take(file, MAX_SCAN_BYTES));
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {
                if contains(&line, br#""type":"user""#) {
                    return true;
                }
            }
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
