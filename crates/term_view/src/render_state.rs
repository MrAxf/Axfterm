//! Estado de filas compartido entre `TerminalView` y `TerminalElement`.
//!
//! Vive en un `Rc<RefCell<_>>`: el bucle de frames aplica el damage del
//! parser y el elemento shapea solo las filas invalidadas (`cache[row]`).

use crate::element::GridRow;
use axf_core::{
    CursorShape, CursorSnapshot, ExitInfo, HyperlinkSpan, ImageId, ImagePixels, ImageSpan,
    MatchSpan, ModeFlags, ScreenFrame, SearchStatus, SelectionSpan, SnapshotCell,
};
use axf_ui::gpui::{CursorStyle, RenderImage, TextRun};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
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
    /// Tramos de imágenes en línea por fila.
    pub(crate) images: Vec<Vec<ImageSpan>>,
    /// La fila continúa en la siguiente por ajuste de línea.
    pub(crate) wrapped: Vec<bool>,
    /// Imágenes que el motor anunció y aún no expulsó.
    pub(crate) textures: HashMap<ImageId, Arc<RenderImage>>,
    /// Imágenes expulsadas cuya textura hay que soltar del atlas en el
    /// próximo `paint` (solo allí hay `Window`).
    pub(crate) dropped: Vec<Arc<RenderImage>>,
    /// Fila shapeada y encajada en la rejilla; `None` = dañada, hay que
    /// volver a shapear.
    pub(crate) cache: Vec<Option<Rc<GridRow>>>,
    /// Cursor visible, con la forma ya resuelta (nunca `Default`).
    pub(crate) cursor: Option<CursorSnapshot>,
    /// Forma que pidió el programa, o `Default`.
    reported_shape: CursorShape,
    /// Forma de los ajustes, para cuando el programa no pide ninguna.
    default_shape: CursorShape,
    pub(crate) mode: ModeFlags,
    pub(crate) display_offset: usize,
    pub(crate) history_size: usize,
    pub(crate) selection: Option<SelectionSpan>,
    /// Coincidencias de búsqueda visibles y la enfocada (si está a la vista).
    pub(crate) search_matches: Vec<MatchSpan>,
    pub(crate) search_active: Option<MatchSpan>,
    /// Último recuento recibido; `None` con la búsqueda cerrada.
    pub(crate) search_status: Option<SearchStatus>,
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
            images: vec![Vec::new(); rows],
            wrapped: vec![false; rows],
            textures: HashMap::new(),
            dropped: Vec::new(),
            cache: vec![None; rows],
            cursor: None,
            reported_shape: CursorShape::Default,
            default_shape: CursorShape::Block,
            mode: ModeFlags::default(),
            display_offset: 0,
            history_size: 0,
            selection: None,
            search_matches: Vec::new(),
            search_active: None,
            search_status: None,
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

    /// Forma del cursor de los ajustes; se nota al momento.
    pub(crate) fn set_default_shape(&mut self, shape: CursorShape) {
        self.default_shape = shape;
        self.resolve_cursor();
    }

    fn resolve_cursor(&mut self) {
        let shape = match self.reported_shape {
            CursorShape::Default => self.default_shape,
            shape => shape,
        };
        if let Some(cursor) = &mut self.cursor {
            cursor.shape = shape;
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
            self.images = vec![Vec::new(); self.rows];
            self.wrapped = vec![false; self.rows];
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
            self.images[update.line] = update.images;
            self.wrapped[update.line] = update.wrapped;
            self.cache[update.line] = None;
        }

        self.cursor = frame.cursor;
        self.reported_shape = frame
            .cursor
            .map_or(CursorShape::Default, |cursor| cursor.shape);
        self.resolve_cursor();
        self.mode = frame.mode;
        self.display_offset = frame.display_offset;
        self.history_size = frame.history_size;
        self.selection = frame.selection;
        match frame.search {
            Some(search) => {
                self.search_matches = search.matches;
                self.search_active = search.active;
                if let Some(status) = search.status {
                    self.search_status = Some(status);
                }
            }
            None => {
                self.search_matches.clear();
                self.search_active = None;
                self.search_status = None;
            }
        }
    }
}

impl RenderState {
    /// Guarda la textura de una imagen nueva del motor.
    pub(crate) fn add_image(&mut self, image: Arc<ImagePixels>) {
        // El evento llega con un solo dueño: se mueven los píxeles sin copiar.
        let ImagePixels {
            id,
            width,
            height,
            bgra,
        } = Arc::try_unwrap(image).unwrap_or_else(|shared| (*shared).clone());
        match axf_ui::raster::bgra_image(width, height, bgra) {
            Some(texture) => {
                if let Some(previous) = self.textures.insert(id, texture) {
                    self.dropped.push(previous);
                }
            }
            None => tracing::warn!(id, width, height, "imagen en línea con búfer inválido"),
        }
    }

    /// Suelta las texturas de imágenes que el motor ya no mostrará.
    pub(crate) fn evict_images(&mut self, ids: &[ImageId]) {
        for id in ids {
            if let Some(texture) = self.textures.remove(id) {
                self.dropped.push(texture);
            }
        }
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
    fn cursor_shape_comes_from_the_settings_until_a_program_asks() {
        let shape = |state: &RenderState| state.cursor.map(|cursor| cursor.shape);
        let mut engine = EngineBench::new(10, 3, 8, 16);
        let mut state = RenderState::new();
        state.set_default_shape(CursorShape::Beam);
        state.apply(engine.frame());
        assert_eq!(shape(&state), Some(CursorShape::Beam));

        engine.advance(b"\x1b[2 q");
        state.apply(engine.frame());
        assert_eq!(shape(&state), Some(CursorShape::Block));
        state.set_default_shape(CursorShape::Underline);
        assert_eq!(shape(&state), Some(CursorShape::Block), "manda el programa");

        // `DECSCUSR 0` devuelve la elección a los ajustes.
        engine.advance(b"\x1b[0 q");
        state.apply(engine.frame());
        assert_eq!(shape(&state), Some(CursorShape::Underline));
    }

    #[test]
    fn images_travel_from_the_engine_to_textures() {
        let mut engine = EngineBench::new(10, 3, 8, 16);
        // RGB negro de 16×16 px: dos celdas en una fila.
        let payload = "A".repeat(16 * 16 * 3 / 3 * 4);
        engine.advance(format!("_Ga=T,f=24,s=16,v=16;{payload}\\").as_bytes());
        let mut frame = engine.frame();
        let events = std::mem::take(&mut frame.events);
        let mut state = RenderState::new();
        state.apply(frame);
        let mut ids = Vec::new();
        for event in events {
            if let axf_core::TerminalEvent::ImageAdded(image) = event {
                ids.push(image.id);
                state.add_image(image);
            }
        }
        assert_eq!(ids.len(), 1);
        assert_eq!(state.images[0].len(), 1);
        assert_eq!(state.images[0][0].id, ids[0]);
        assert!(state.textures.contains_key(&ids[0]));

        state.evict_images(&ids);
        assert!(state.textures.is_empty());
        assert_eq!(state.dropped.len(), 1);
    }

    #[test]
    fn search_travels_from_the_engine() {
        let mut engine = EngineBench::new(20, 3, 8, 16);
        engine.advance(b"uno dos uno");
        engine.search(&axf_core::SearchQuery {
            text: "uno".into(),
            ..Default::default()
        });
        let mut state = RenderState::new();
        state.apply(engine.frame());
        assert_eq!(state.search_matches.len(), 2);
        assert!(state.search_active.is_some());
        assert_eq!(state.search_status.as_ref().map(|s| s.total), Some(2));

        // Un frame sin recuento conserva el anterior.
        state.apply(engine.frame());
        assert_eq!(state.search_status.as_ref().map(|s| s.total), Some(2));

        engine.search_clear();
        state.apply(engine.frame());
        assert!(state.search_matches.is_empty());
        assert!(state.search_status.is_none());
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
