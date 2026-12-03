//! Interruptores de diagnóstico del render, leídos del entorno al crear la vista.

/// Flags de depuración del pintado (`AXFTERM_*`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DebugRender {
    /// `AXFTERM_TRACE_CELLS`: F12 vuelca el grid.
    pub(crate) trace_cells: bool,
    /// `AXFTERM_DEBUG_NO_UNDERLINE`: sin subrayado ni tachado.
    pub(crate) no_underline: bool,
    /// `AXFTERM_DEBUG_NO_BG`: sin fondos por celda.
    pub(crate) no_bg: bool,
    /// `AXFTERM_DEBUG_BG_OVERLAP`: fondos con 1 px de solape vertical.
    pub(crate) bg_overlap: bool,
    /// `AXFTERM_DEBUG_ROW_LINES`: líneas entre filas.
    pub(crate) row_lines: bool,
}

impl DebugRender {
    pub(crate) fn from_env() -> Self {
        Self {
            trace_cells: env_flag("AXFTERM_TRACE_CELLS"),
            no_underline: env_flag("AXFTERM_DEBUG_NO_UNDERLINE"),
            no_bg: env_flag("AXFTERM_DEBUG_NO_BG"),
            bg_overlap: env_flag("AXFTERM_DEBUG_BG_OVERLAP"),
            row_lines: env_flag("AXFTERM_DEBUG_ROW_LINES"),
        }
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| value != "0")
}
