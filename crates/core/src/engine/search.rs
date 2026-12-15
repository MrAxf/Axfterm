//! Búsqueda en pantalla + historial (M15).
//!
//! Corre en el hilo parser, dueño de `Term`, con la búsqueda por regex de
//! alacritty (`RegexSearch`, `RegexIter`), que ya trata las filas partidas por
//! ajuste de línea como una sola. La vista recibe en cada frame las
//! coincidencias visibles y, tras un recuento, el total, el índice de la
//! enfocada y las marcas de la scrollbar.
//!
//! La coincidencia enfocada se guarda en coordenadas del grid. Cuando llega
//! salida nueva se desplaza lo que el historial creció (o lo que alacritty
//! movió el viewport para fijarlo) y se comprueba que sigue coincidiendo; si
//! no se puede saber, se reelige entre las visibles.

use super::effective_scrollback;
use super::terminal_core::TerminalCore;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Tope de coincidencias que cuenta un recuento.
pub const MAX_MATCHES: usize = 10_000;
/// Tope de coincidencias resaltadas en el viewport (regex patológicas).
const MAX_VISIBLE: usize = 2_000;
/// Resolución de las marcas de la scrollbar.
pub const MARKER_BUCKETS: usize = 500;
/// Caracteres con significado en la sintaxis de regex.
const META: &str = "\\.+*?()|[]{}^$#&-~";

/// Consulta de búsqueda tal como la escribe el usuario.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// Texto buscado.
    pub text: String,
    /// Distinguir mayúsculas y minúsculas.
    pub case_sensitive: bool,
    /// Solo palabras completas.
    pub whole_word: bool,
    /// `text` es una expresión regular (si no, se busca literal).
    pub regex: bool,
}

impl SearchQuery {
    /// Patrón para `RegexSearch`; `None` si no hay nada que buscar.
    ///
    /// Las mayúsculas se fijan con una bandera en línea, que manda sobre la
    /// distinción automática de alacritty. La palabra completa usa el límite
    /// ASCII (`(?-u:\b)`): el DFA perezoso no admite el de Unicode.
    pub fn pattern(&self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        let body = if self.regex {
            self.text.clone()
        } else {
            escape_literal(&self.text)
        };
        let body = if self.whole_word {
            format!(r"(?-u:\b)(?:{body})(?-u:\b)")
        } else {
            body
        };
        let flags = if self.case_sensitive { "(?-i)" } else { "(?i)" };
        Some(format!("{flags}{body}"))
    }
}

/// Escapa los metacaracteres de regex para buscar `text` literal.
pub(crate) fn escape_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if META.contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Dirección de un salto entre coincidencias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchDirection {
    /// Hacia abajo (más reciente).
    Next,
    /// Hacia arriba (más antigua).
    Previous,
}

/// Coincidencia en coordenadas del viewport; puede ocupar varias filas si la
/// línea está partida por ajuste. El fin es inclusivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchSpan {
    /// Fila inicial.
    pub start_line: usize,
    /// Columna inicial.
    pub start_col: usize,
    /// Fila final.
    pub end_line: usize,
    /// Columna final (inclusive).
    pub end_col: usize,
}

/// Resultado de un recuento sobre todo el buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchStatus {
    /// Posición (0-based) de la coincidencia enfocada, si se conoce.
    pub index: Option<usize>,
    /// Coincidencias contadas (como mucho [`MAX_MATCHES`]).
    pub total: usize,
    /// Se llegó al tope: hay más de `total`.
    pub capped: bool,
    /// La regex no compila.
    pub error: Option<String>,
    /// Marcas de la scrollbar: cubetas de altura (0 arriba del historial,
    /// [`MARKER_BUCKETS`] abajo) que contienen alguna coincidencia.
    pub markers: Arc<[u16]>,
}

impl SearchStatus {
    /// Posición vertical (0 arriba, 1 abajo) del centro de cada marca.
    pub fn marker_positions(&self) -> impl Iterator<Item = f32> + '_ {
        self.markers
            .iter()
            .map(|bucket| (f32::from(*bucket) + 0.5) / MARKER_BUCKETS as f32)
    }
}

/// Búsqueda dentro de un frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchFrame {
    /// Coincidencias visibles.
    pub matches: Vec<MatchSpan>,
    /// La enfocada, si está a la vista.
    pub active: Option<MatchSpan>,
    /// Recuento nuevo; `None` si no cambió desde el último frame.
    pub status: Option<SearchStatus>,
}

/// Estado de la búsqueda abierta.
#[derive(Default)]
pub(crate) struct SearchState {
    regex: Option<RegexSearch>,
    error: Option<String>,
    focused: Option<Match>,
    /// La enfocada se perdió (salida, resize): se reelige entre las visibles.
    lost: bool,
    /// Hay que enviar un recuento en el próximo frame.
    status_pending: bool,
}

/// Historial y viewport antes de un lote, para anclar la enfocada.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SearchAnchor {
    history: usize,
    offset: usize,
}

impl TerminalCore {
    /// Abre o cambia la búsqueda. Enfoca la coincidencia más cercana por
    /// encima de la anterior o, si no había, del final del viewport.
    pub(crate) fn search_set(&mut self, query: &SearchQuery) {
        let state = self.search.get_or_insert_with(SearchState::default);
        let previous = state.focused.take();
        state.lost = false;
        state.status_pending = true;
        state.error = None;
        state.regex = match query.pattern() {
            None => None,
            Some(pattern) => match RegexSearch::new(&pattern) {
                Ok(regex) => Some(regex),
                Err(_) => {
                    state.error = Some("Expresión regular no válida".into());
                    None
                }
            },
        };
        let origin = previous
            .map(|found| *found.end())
            .unwrap_or_else(|| viewport_bottom(&self.term));
        self.search_focus_from(origin, Direction::Left, Side::Right);
    }

    /// Salta a la coincidencia siguiente o anterior (da la vuelta).
    pub(crate) fn search_step(&mut self, direction: SearchDirection) {
        let Some(state) = &self.search else {
            return;
        };
        let term = &self.term;
        let (origin, direction, side) = match (state.focused.clone(), direction) {
            (Some(found), SearchDirection::Next) => (
                found.end().add(term, Boundary::None, 1),
                Direction::Right,
                Side::Left,
            ),
            (Some(found), SearchDirection::Previous) => (
                found.start().sub(term, Boundary::None, 1),
                Direction::Left,
                Side::Right,
            ),
            (None, SearchDirection::Next) => (viewport_top(term), Direction::Right, Side::Left),
            (None, SearchDirection::Previous) => {
                (viewport_bottom(term), Direction::Left, Side::Right)
            }
        };
        self.search_focus_from(origin, direction, side);
    }

    /// Pide un recuento para el próximo frame.
    pub(crate) fn search_recount(&mut self) {
        if let Some(state) = &mut self.search {
            state.status_pending = true;
        }
    }

    /// Cierra la búsqueda.
    pub(crate) fn search_clear(&mut self) {
        self.search = None;
    }

    /// La enfocada deja de ser fiable (resize, reflujo).
    pub(crate) fn search_lose_focus(&mut self) {
        if let Some(state) = &mut self.search
            && state.focused.take().is_some()
        {
            state.lost = true;
            state.status_pending = true;
        }
    }

    /// Foto del historial antes de un lote, solo si hay algo que anclar.
    pub(crate) fn search_anchor(&self) -> Option<SearchAnchor> {
        self.search.as_ref()?.focused.as_ref()?;
        let grid = self.term.grid();
        Some(SearchAnchor {
            history: grid.history_size(),
            offset: grid.display_offset(),
        })
    }

    /// Desplaza la enfocada lo que movió la salida y comprueba que sigue
    /// coincidiendo; si no, la marca como perdida.
    pub(crate) fn search_after_output(&mut self, before: SearchAnchor) {
        let limit = effective_scrollback(self.requested_scrollback, self.term.columns());
        let grid = self.term.grid();
        let history = grid.history_size();
        let offset = grid.display_offset();
        let shift = if before.history < limit {
            // Historial sin llenar: crece lo mismo que sube el contenido.
            history.checked_sub(before.history)
        } else if before.offset > 0 && offset < history {
            // Lleno y con el viewport fijado: alacritty sube el desplazamiento
            // lo mismo que rota el historial.
            offset.checked_sub(before.offset)
        } else {
            // Sin forma de medirlo: se prueba sin desplazar.
            Some(0)
        };
        let Some(state) = &mut self.search else {
            return;
        };
        let Some(found) = state.focused.take() else {
            return;
        };
        let moved = shift.and_then(|shift| {
            let shift = i32::try_from(shift).ok()?;
            let start = Point::new(Line(found.start().line.0 - shift), found.start().column);
            let end = Point::new(Line(found.end().line.0 - shift), found.end().column);
            Some(start..=end)
        });
        let valid = match (&moved, &mut state.regex) {
            (Some(candidate), Some(regex)) => still_matches(&self.term, regex, candidate),
            _ => false,
        };
        if valid {
            state.focused = moved;
        } else {
            state.lost = true;
            state.status_pending = true;
        }
    }

    /// Búsqueda del frame: visibles, enfocada y, si toca, recuento.
    pub(crate) fn search_frame(&mut self) -> Option<SearchFrame> {
        let state = self.search.as_mut()?;
        let term = &self.term;
        let rows = term.screen_lines();
        let cols = term.columns();
        let offset = term.grid().display_offset();
        let Some(regex) = state.regex.as_mut() else {
            let status = std::mem::take(&mut state.status_pending).then(|| SearchStatus {
                error: state.error.clone(),
                markers: Arc::from(Vec::new()),
                ..SearchStatus::default()
            });
            return Some(SearchFrame {
                status,
                ..SearchFrame::default()
            });
        };

        let visible = visible_matches(term, regex);
        if state.lost {
            state.lost = false;
            state.focused = visible.first().cloned();
            state.status_pending = true;
        }
        let status = std::mem::take(&mut state.status_pending)
            .then(|| count(term, regex, state.focused.as_ref()));
        let matches = visible
            .iter()
            .filter_map(|found| viewport_span(found, offset, rows, cols))
            .collect();
        let active = state
            .focused
            .as_ref()
            .and_then(|found| viewport_span(found, offset, rows, cols));
        Some(SearchFrame {
            matches,
            active,
            status,
        })
    }

    fn search_focus_from(&mut self, origin: Point, direction: Direction, side: Side) {
        let Some(state) = &mut self.search else {
            return;
        };
        state.status_pending = true;
        state.lost = false;
        let Some(regex) = &mut state.regex else {
            state.focused = None;
            return;
        };
        state.focused = self.term.search_next(regex, origin, direction, side, None);
        self.search_reveal();
    }

    /// Desplaza el viewport para que la enfocada quede a la vista, a un
    /// tercio de la altura si estaba fuera.
    fn search_reveal(&mut self) {
        let Some(found) = self.search.as_ref().and_then(|state| state.focused.clone()) else {
            return;
        };
        let grid = self.term.grid();
        let rows = grid.screen_lines() as i32;
        let offset = grid.display_offset() as i32;
        let history = grid.history_size() as i32;
        let top = -offset;
        let bottom = rows - 1 - offset;
        let (first, last) = (found.start().line.0, found.end().line.0);
        if first >= top && last <= bottom {
            return;
        }
        let wanted = (rows / 3 - first).clamp(0, history);
        self.term.scroll_display(Scroll::Delta(wanted - offset));
    }
}

fn viewport_top<T>(term: &Term<T>) -> Point {
    let offset = term.grid().display_offset() as i32;
    Point::new(Line(-offset), Column(0))
}

fn viewport_bottom<T>(term: &Term<T>) -> Point {
    let offset = term.grid().display_offset() as i32;
    let rows = term.screen_lines() as i32;
    Point::new(Line(rows - 1 - offset), term.last_column())
}

/// `true` si `candidate` sigue dentro del buffer y coincide en su sitio.
fn still_matches<T>(term: &Term<T>, regex: &mut RegexSearch, candidate: &Match) -> bool {
    let (start, end) = (*candidate.start(), *candidate.end());
    if start.line < term.topmost_line() || end.line > term.bottommost_line() {
        return false;
    }
    term.regex_search_right(regex, start, end)
        .is_some_and(|found| found == *candidate)
}

/// Coincidencias de las líneas lógicas que toca el viewport.
fn visible_matches<T>(term: &Term<T>, regex: &mut RegexSearch) -> Vec<Match> {
    let start = term.line_search_left(viewport_top(term));
    let end = term.line_search_right(viewport_bottom(term));
    RegexIter::new(start, end, Direction::Right, term, regex)
        .take(MAX_VISIBLE)
        .collect()
}

/// Recorre todo el buffer: total, índice de la enfocada y marcas.
fn count<T>(term: &Term<T>, regex: &mut RegexSearch, focused: Option<&Match>) -> SearchStatus {
    let topmost = term.topmost_line();
    let start = Point::new(topmost, Column(0));
    let end = Point::new(term.bottommost_line(), term.last_column());
    let total_lines = term.total_lines().max(1) as f32;
    let mut buckets = BTreeSet::new();
    let mut status = SearchStatus::default();
    for found in RegexIter::new(start, end, Direction::Right, term, regex) {
        if status.total == MAX_MATCHES {
            status.capped = true;
            break;
        }
        if focused == Some(&found) {
            status.index = Some(status.total);
        }
        let position = (found.start().line.0 - topmost.0) as f32 / total_lines;
        let bucket = ((position * MARKER_BUCKETS as f32) as usize).min(MARKER_BUCKETS - 1);
        buckets.insert(u16::try_from(bucket).unwrap_or(u16::MAX));
        status.total += 1;
    }
    status.markers = buckets.into_iter().collect::<Vec<_>>().into();
    status
}

/// Proyecta una coincidencia al viewport; `None` si queda fuera.
fn viewport_span(found: &Match, offset: usize, rows: usize, cols: usize) -> Option<MatchSpan> {
    if rows == 0 || cols == 0 {
        return None;
    }
    let offset = offset as i32;
    let rows_i = rows as i32;
    let start = found.start().line.0 + offset;
    let end = found.end().line.0 + offset;
    if end < 0 || start >= rows_i {
        return None;
    }
    let start_col = if start < 0 {
        0
    } else {
        found.start().column.0.min(cols - 1)
    };
    let end_col = if end >= rows_i {
        cols - 1
    } else {
        found.end().column.0.min(cols - 1)
    };
    Some(MatchSpan {
        start_line: start.clamp(0, rows_i - 1) as usize,
        start_col,
        end_line: end.clamp(0, rows_i - 1) as usize,
        end_col,
    })
}

#[cfg(test)]
mod tests;
