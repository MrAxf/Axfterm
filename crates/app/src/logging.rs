//! Logs opt-in: solo con `AXFTERM_LOG` definido se escribe
//! `<config>/logs/axfterm.log`. Sin red, sin consola en release.

use std::fs::OpenOptions;
use std::path::Path;
use std::sync::Mutex;

use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// Variable que activa los logs y fija el filtro de nivel (`info`, `debug`…).
const LOG_ENV: &str = "AXFTERM_LOG";

/// Instala el subscriber si `AXFTERM_LOG` está definido.
pub(crate) fn init(logs_dir: &Path) {
    let Ok(level) = std::env::var(LOG_ENV) else {
        return;
    };
    let level = match level.trim().to_ascii_lowercase().as_str() {
        "trace" => tracing::Level::TRACE,
        "debug" => tracing::Level::DEBUG,
        "warn" => tracing::Level::WARN,
        "error" => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    };
    if std::fs::create_dir_all(logs_dir).is_err() {
        return;
    }
    let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs_dir.join("axfterm.log"))
    else {
        return;
    };
    let layer = fmt::layer()
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .with_filter(tracing_subscriber::filter::LevelFilter::from_level(level));
    let _ = tracing_subscriber::registry().with(layer).try_init();
}
