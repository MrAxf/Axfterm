//! Rangos válidos de los campos numéricos de la config. Los usan la
//! validación y los controles del panel de ajustes, así no se duplican.

use std::ops::RangeInclusive;

/// `ui.font_size`.
pub const UI_FONT_SIZE: RangeInclusive<f32> = 11.0..=24.0;
/// `ui.scale`.
pub const UI_SCALE: RangeInclusive<f32> = 0.8..=2.0;
/// `terminal.font_size`.
pub const TERMINAL_FONT_SIZE: RangeInclusive<f32> = 8.0..=32.0;
/// `terminal.line_height`.
pub const TERMINAL_LINE_HEIGHT: RangeInclusive<f32> = 1.0..=2.5;
/// `terminal.image_memory_mb`.
pub const IMAGE_MEMORY_MB: RangeInclusive<u32> = 16..=1024;
/// `agents.scan_interval_ms`.
pub const SCAN_INTERVAL_MS: RangeInclusive<u64> = 500..=5000;
/// `containers.refresh_ms`.
pub const CONTAINERS_REFRESH_MS: RangeInclusive<u64> = 1000..=60_000;
/// `containers.logs_tail`.
pub const CONTAINERS_LOGS_TAIL: RangeInclusive<u32> = 0..=100_000;
/// `git.refresh_ms`.
pub const GIT_REFRESH_MS: RangeInclusive<u64> = 1000..=60_000;
/// `ports.refresh_ms`.
pub const PORTS_REFRESH_MS: RangeInclusive<u64> = 1000..=60_000;
