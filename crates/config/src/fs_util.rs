//! Utilidades de disco compartidas: escritura atómica, lectura acotada,
//! backups fechados y marca de tiempo UTC.
//!
//! La usan `config.toml` y, desde el crate de workspace, `session.json`. Todas
//! las funciones hacen E/S bloqueante: el llamador las ejecuta fuera del hilo
//! de UI.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Escribe `bytes` en `path` de forma atómica: temporal en el mismo
/// directorio, `fsync` y `rename`. Si algo falla, el archivo original no se
/// toca y el temporal se borra.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let suffix = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archivo".into());
    let temp = path.with_file_name(format!(".{name}.tmp.{}.{suffix}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Lee un archivo de texto con un tope de tamaño.
///
/// `Ok(None)` si no existe; `ErrorKind::FileTooLarge` si supera `max_bytes`.
pub fn read_bounded(path: &Path, max_bytes: u64) -> std::io::Result<Option<String>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if metadata.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::FileTooLarge,
            format!("supera el límite de {max_bytes} bytes"),
        ));
    }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Aparta un archivo dañado como `<nombre>.bak-YYYYMMDD-HHMMSS` (UTC) junto
/// al original. Devuelve la ruta del backup, o `None` si el archivo no
/// existía. Nunca sobrescribe un backup anterior.
pub fn backup_file(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let stamp = utc_stamp();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archivo".into());
    for attempt in 0..100u32 {
        let candidate = if attempt == 0 {
            format!("{name}.bak-{stamp}")
        } else {
            format!("{name}.bak-{stamp}-{attempt}")
        };
        let backup = path.with_file_name(candidate);
        if backup.exists() {
            continue;
        }
        std::fs::rename(path, &backup)?;
        return Ok(Some(backup));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no queda un nombre de backup libre",
    ))
}

/// Sufijo `YYYYMMDD-HHMMSS` (UTC) del instante actual.
pub fn utc_stamp() -> String {
    utc_stamp_at(SystemTime::now())
}

/// Sufijo `YYYYMMDD-HHMMSS` (UTC) de un instante dado.
pub fn utc_stamp_at(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let time_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = time_of_day / 3_600;
    let minute = (time_of_day % 3_600) / 60;
    let second = time_of_day % 60;
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

// Howard Hinnant, `civil_from_days` (dominio público).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Directorio temporal único para tests.
#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "axf-config-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("crea dir temporal");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stamp_has_the_expected_shape() {
        assert_eq!(utc_stamp_at(UNIX_EPOCH), "19700101-000000");
        assert_eq!(
            utc_stamp_at(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            "20231114-221320"
        );
    }

    #[test]
    fn atomic_write_replaces_content_and_leaves_no_temp() {
        let dir = test_dir("atomic");
        let path = dir.join("config.toml");
        write_atomic(&path, b"a = 1\n").expect("primera escritura");
        write_atomic(&path, b"a = 2\n").expect("segunda escritura");
        assert_eq!(std::fs::read_to_string(&path).expect("lee"), "a = 2\n");
        let entries = std::fs::read_dir(&dir).expect("lee dir").count();
        assert_eq!(entries, 1, "no quedan temporales");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn read_bounded_handles_missing_and_large_files() {
        let dir = test_dir("bounded");
        let path = dir.join("session.json");
        assert_eq!(read_bounded(&path, 8).expect("ausente"), None);
        std::fs::write(&path, "0123456789").expect("escribe");
        let error = read_bounded(&path, 8).expect_err("demasiado grande");
        assert_eq!(error.kind(), std::io::ErrorKind::FileTooLarge);
        assert_eq!(
            read_bounded(&path, 64).expect("cabe").as_deref(),
            Some("0123456789")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backups_never_overwrite_each_other() {
        let dir = test_dir("backup");
        let path = dir.join("session.json");
        assert_eq!(backup_file(&path).expect("ausente"), None);
        std::fs::write(&path, "uno").expect("escribe");
        let first = backup_file(&path).expect("backup").expect("ruta");
        std::fs::write(&path, "dos").expect("escribe");
        let second = backup_file(&path).expect("backup").expect("ruta");
        assert_ne!(first, second);
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(first).expect("lee"), "uno");
        assert_eq!(std::fs::read_to_string(second).expect("lee"), "dos");
        let _ = std::fs::remove_dir_all(dir);
    }
}
