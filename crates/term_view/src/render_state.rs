//! Estado de filas compartido entre `TerminalView` y `TerminalElement`.
//!
//! Vive en un `Rc<RefCell<_>>`: el bucle de frames aplica el damage del
//! parser y el elemento shapea solo las filas invalidadas (`cache[row]`).

use crate::element::GridRow;
use axf_core::{
    CursorSnapshot, ExitInfo, HyperlinkSpan, ModeFlags, ScreenFrame, SelectionSpan, SnapshotCell,
};
use axf_ui::gpui::{CursorStyle, TextRun};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Margen tras una entrada del usuario en el que la salida se considera su
/// eco o el redibujado que provoca (no actividad propia del programa).
pub(crate) const ECHO_WINDOW: Duration = Duration::from_millis(500);

/// Grid visible, modos y caché de shaping por fila.
pub(crate) struct RenderState {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) cells: Vec<Vec<SnapshotCell>>,
    pub(crate) combining: Vec<Vec<(usize, char)>>,
    pub(crate) links: Vec<Vec<HyperlinkSpan>>,
    /// Fila shapeada y encajada en la rejilla; `None` = dañada, hay que
    /// volver a shapear.
    pub(crate) cache: Vec<Option<Rc<GridRow>>>,
    pub(crate) cursor: Option<CursorSnapshot>,
    pub(crate) mode: ModeFlags,
    pub(crate) display_offset: usize,
    pub(crate) history_size: usize,
    pub(crate) selection: Option<SelectionSpan>,
    pub(crate) ended: bool,
    pub(crate) exited: Option<ExitInfo>,
    pub(crate) bell_flash: bool,
    pub(crate) last_output: Option<Instant>,
    /// Última entrada enviada al PTY (teclado, IME, pegado, ratón, foco).
    pub(crate) last_input: Option<Instant>,
    /// Última salida no provocada por la entrada del usuario (fuera de
    /// [`ECHO_WINDOW`]): la que cuenta como actividad de un agente.
    pub(crate) last_unprompted_output: Option<Instant>,
    /// Cursor de ratón pedido por la aplicación (`OSC 22`); `None` = normal.
    pub(crate) mouse_cursor: Option<CursorStyle>,
    /// Búferes reutilizados al construir los runs de una fila.
    pub(crate) scratch_text: String,
    pub(crate) scratch_runs: Vec<TextRun>,
    pub(crate) scratch_columns: Vec<(usize, usize)>,
}

impl RenderState {
    pub(crate) fn new() -> Self {
        let cols = 80;
        let rows = 24;
        Self {
            cols,
            rows,
            cells: vec![vec![SnapshotCell::default(); cols]; rows],
            combining: vec![Vec::new(); rows],
            links: vec![Vec::new(); rows],
            cache: vec![None; rows],
            cursor: None,
            mode: ModeFlags::default(),
            display_offset: 0,
            history_size: 0,
            selection: None,
            ended: false,
            exited: None,
            bell_flash: false,
            last_output: None,
            last_input: None,
            last_unprompted_output: None,
            mouse_cursor: None,
            scratch_text: String::new(),
            scratch_runs: Vec::new(),
            scratch_columns: Vec::new(),
        }
    }

    /// Anota una salida del PTY en `now`; solo cuenta como no provocada si no
    /// hubo entrada en los [`ECHO_WINDOW`] anteriores.
    pub(crate) fn note_output(&mut self, now: Instant) {
        self.last_output = Some(now);
        let echo = self
            .last_input
            .is_some_and(|input| now.saturating_duration_since(input) < ECHO_WINDOW);
        if !echo {
            self.last_unprompted_output = Some(now);
        }
    }

    /// Descarta todo el shaping (cambio de fuente, tema o escala).
    pub(crate) fn invalidate_caches(&mut self) {
        self.cache = vec![None; self.rows];
        self.scratch_text.clear();
        self.scratch_runs.clear();
        self.scratch_columns.clear();
    }

    /// Aplica un frame del parser: reemplaza las filas dañadas e invalida solo
    /// su caché; un frame completo, un resize o un scroll lo reinician todo.
    pub(crate) fn apply(&mut self, frame: ScreenFrame) {
        let resized = frame.cols != self.cols || frame.rows != self.rows;
        let scrolled = frame.display_offset != self.display_offset;
        if frame.full || resized || scrolled {
            self.cols = frame.cols.max(1);
            self.rows = frame.rows.max(1);
            self.cells = vec![vec![SnapshotCell::default(); self.cols]; self.rows];
            self.combining = vec![Vec::new(); self.rows];
            self.links = vec![Vec::new(); self.rows];
            self.cache = vec![None; self.rows];
            self.scratch_text.clear();
            self.scratch_runs.clear();
            self.scratch_columns.clear();
        }

        for update in frame.updates {
            if update.line >= self.rows {
                continue;
            }
            let mut cells = update.cells;
            cells.resize(self.cols, SnapshotCell::default());
            cells.truncate(self.cols);
            self.cells[update.line] = cells;
            self.combining[update.line] = update.combining;
            self.links[update.line] = update.links;
            self.cache[update.line] = None;
        }

        self.cursor = frame.cursor;
        self.mode = frame.mode;
        self.display_offset = frame.display_offset;
        self.history_size = frame.history_size;
        self.selection = frame.selection;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_core::EngineBench;

    #[test]
    fn applies_frames_from_the_engine() {
        let mut engine = EngineBench::new(10, 3, 8, 16);
        engine.advance(b"hola");
        let mut state = RenderState::new();
        state.apply(engine.frame());
        assert_eq!((state.cols, state.rows), (10, 3));
        let text: String = state.cells[0].iter().take(4).map(|cell| cell.ch).collect();
        assert_eq!(text, "hola");
        assert!(state.cache.iter().all(Option::is_none));
    }

    #[test]
    fn echo_of_user_input_is_not_unprompted_output() {
        let start = Instant::now();
        let mut state = RenderState::new();

        // Sin entrada previa: toda salida es propia del programa.
        state.note_output(start);
        assert_eq!(state.last_output, Some(start));
        assert_eq!(state.last_unprompted_output, Some(start));

        // Eco de una tecla: actualiza la salida, no la actividad propia.
        let typed = start + Duration::from_secs(5);
        state.last_input = Some(typed);
        let echo = typed + Duration::from_millis(30);
        state.note_output(echo);
        assert_eq!(state.last_output, Some(echo));
        assert_eq!(state.last_unprompted_output, Some(start));

        // Pasado el margen, la salida vuelve a contar.
        let later = typed + ECHO_WINDOW;
        state.note_output(later);
        assert_eq!(state.last_unprompted_output, Some(later));
    }
}
