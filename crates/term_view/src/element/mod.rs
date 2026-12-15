//! `TerminalElement`: elemento GPUI que pinta el grid de una `TerminalView`.
//!
//! - `layout`: métricas de celda (fuente, ancho, altura de línea).
//! - `text`: colores de celda y runs de texto por fila.
//! - `paint`: fondos, selección, enlaces, cursor y scrollbar.
//! - `search`: resaltado de la búsqueda y marcas en la scrollbar.
//! - `drawn_glyph`: glifos dibujados como quads: elementos de bloque
//!   (`block_glyph`, U+2580–U+259F) y cajas (`box_glyph`, U+2500–U+257F).
//! - `row_glyphs`: glifos encajados en su celda con baseline fija.
//! - `images`: imágenes en línea (Sixel, kitty graphics) recortadas a sus celdas.
//!
//! `prepaint` informa del tamaño a la vista (resize del parser y del PTY) y
//! shapea solo las filas sin caché; `paint` no shapea nada.

mod block_glyph;
mod box_glyph;
mod drawn_glyph;
mod images;
mod layout;
mod paint;
mod row_glyphs;
mod search;
mod text;

pub(crate) use layout::{GridGeometry, Metrics};
pub(crate) use row_glyphs::GridRow;

use crate::debug::DebugRender;
use crate::links::CellSpan;
use crate::render_state::RenderState;
use crate::view::TerminalView;
use axf_core::{CursorShape, CursorSnapshot};
use axf_ui::gpui::{
    App, Bounds, CursorStyle, Element, ElementId, Entity, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, ShapedLine, Size, Style, TextAlign,
    TextRun, UnderlineStyle, Window, fill, point, px, size,
};
use paint::{GridPainter, paint_scrollbar};
use search::paint_search_markers;
use std::cell::RefCell;
use std::rc::Rc;

/// Elemento de render del grid. Se crea en cada `render` de la vista.
pub(crate) struct TerminalElement {
    pub(crate) view: Entity<TerminalView>,
    pub(crate) state: Rc<RefCell<RenderState>>,
    pub(crate) metrics: Metrics,
    pub(crate) debug: DebugRender,
    /// Texto de composición del IME, pintado sobre el cursor.
    pub(crate) preedit: String,
    /// Foco y fase del parpadeo del cursor.
    pub(crate) cursor: CursorPaint,
    /// Scrollbar overlay; `None` = oculta.
    pub(crate) scrollbar: Option<ScrollbarPaint>,
    /// Tramos del enlace resaltado bajo el ratón (subrayado y mano).
    pub(crate) link_hover: Vec<CellSpan>,
}

/// Cómo pintar el cursor en este frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CursorPaint {
    /// Terminal enfocada en una ventana activa: sin foco, cursor hueco.
    pub(crate) focused: bool,
    /// Fase visible del parpadeo.
    pub(crate) visible: bool,
}

/// Cómo pintar la scrollbar overlay en este frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollbarPaint {
    /// Opacidad del desvanecido (0..=1).
    pub(crate) opacity: f32,
    /// Ancho del pulgar.
    pub(crate) width: Pixels,
    /// Ratón encima o arrastrando: pulgar más visible y con carril.
    pub(crate) emphasized: bool,
    /// Ancho del carril a la derecha del grid (el padding de la vista).
    pub(crate) lane: Pixels,
}

/// Resultado de `prepaint`: filas shapeadas y geometría del frame.
pub(crate) struct PrepaintState {
    lines: Vec<(usize, Rc<GridRow>)>,
    preedit: Option<(ShapedLine, Point<Pixels>)>,
    /// Glifo bajo un cursor de bloque sólido, en el color del fondo.
    cursor_glyph: Option<GridRow>,
    rows: usize,
    cols: usize,
    origin: Point<Pixels>,
    /// Zona del grid para el cursor de ratón pedido con `OSC 22`.
    hitbox: Hitbox,
}

impl TerminalElement {
    /// Columna de `row` que se shapea aparte para que una ligadura no cruce
    /// el cursor de bloque. Con cualquier foco o fase del parpadeo, para no
    /// volver a shapear la fila a cada parpadeo.
    fn split_column(&self, state: &RenderState, row: usize) -> Option<usize> {
        if !self.metrics.ligatures {
            return None;
        }
        let cursor = state
            .cursor
            .filter(|cursor| cursor.line == row && cursor.shape == CursorShape::Block)?;
        let cell = state.cells.get(row)?.get(cursor.column)?;
        let blank = cell.attrs.hidden
            || cell.attrs.wide_spacer
            || matches!(cell.ch, ' ' | '\0')
            || drawn_glyph::drawn_glyph(cell.ch).is_some();
        (!blank).then_some(cursor.column)
    }

    /// Shapea las filas visibles reutilizando la caché de las no dañadas.
    fn shape_rows(&self, visible: usize, window: &mut Window) -> Vec<(usize, Rc<GridRow>)> {
        let mut state = self.state.borrow_mut();
        let mut lines = Vec::with_capacity(visible);
        for row in 0..visible {
            let split = self.split_column(&state, row);
            if let Some(cached) = state.cache[row].as_ref()
                && cached.split() == split
            {
                lines.push((row, cached.clone()));
                continue;
            }
            let RenderState {
                cells,
                combining,
                cache,
                scratch_text,
                scratch_runs,
                scratch_columns,
                ..
            } = &mut *state;
            text::row_text_runs(
                &cells[row],
                &combining[row],
                &self.metrics,
                self.debug,
                text::RowText {
                    text: scratch_text,
                    runs: scratch_runs,
                    columns: scratch_columns,
                },
            );
            // Sin corte, un solo segmento; con él, antes / celda / después.
            let cut = split
                .and_then(|column| text::cell_bytes(scratch_columns, column, scratch_text.len()));
            let whole = 0..scratch_text.len();
            let ranges = match &cut {
                Some(cell) => vec![0..cell.start, cell.clone(), cell.end..whole.end],
                None => vec![whole],
            };
            let text_system = window.text_system();
            let layouts: Vec<_> = ranges
                .into_iter()
                .filter(|range| !range.is_empty())
                .map(|range| {
                    let layout = if cut.is_some() {
                        let runs = text::slice_runs(scratch_runs, range.clone());
                        text_system.layout_line(
                            &scratch_text[range.clone()],
                            self.metrics.font_size,
                            &runs,
                            None,
                        )
                    } else {
                        text_system.layout_line(
                            scratch_text,
                            self.metrics.font_size,
                            scratch_runs,
                            None,
                        )
                    };
                    (range.start, layout)
                })
                .collect();
            let segments: Vec<_> = layouts
                .iter()
                .map(|(offset, layout)| (*offset, layout.as_ref()))
                .collect();
            let line = Rc::new(
                GridRow::build(
                    scratch_text,
                    &segments,
                    scratch_columns,
                    scratch_runs,
                    cells[row].len(),
                )
                .with_split(split),
            );
            cache[row] = Some(line.clone());
            lines.push((row, line));
        }
        lines
    }

    /// Shapea el preedit del IME en la posición del cursor.
    fn shape_preedit(
        &self,
        cursor: Option<CursorSnapshot>,
        origin: Point<Pixels>,
        window: &mut Window,
    ) -> Option<(ShapedLine, Point<Pixels>)> {
        if self.preedit.is_empty() {
            return None;
        }
        let cursor = cursor.unwrap_or(CursorSnapshot {
            line: 0,
            column: 0,
            shape: CursorShape::Block,
        });
        let run = TextRun {
            len: self.preedit.len(),
            font: self.metrics.font.clone(),
            color: self.metrics.palette.foreground,
            background_color: None,
            underline: Some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(self.metrics.palette.cursor),
                wavy: false,
            }),
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            self.preedit.clone().into(),
            self.metrics.font_size,
            &[run],
            None,
        );
        let origin = point(
            origin.x + self.metrics.cell_width * cursor.column,
            origin.y + self.metrics.line_height * cursor.line,
        );
        Some((line, origin))
    }
}

impl TerminalElement {
    /// Shapea el carácter bajo un cursor de bloque sólido para pintarlo
    /// invertido encima del bloque.
    fn shape_cursor_glyph(&self, window: &mut Window) -> Option<GridRow> {
        if !self.cursor.focused || !self.cursor.visible || !self.preedit.is_empty() {
            return None;
        }
        let state = self.state.borrow();
        let cursor = state
            .cursor
            .filter(|cursor| cursor.shape == CursorShape::Block)?;
        let cell = state.cells.get(cursor.line)?.get(cursor.column)?;
        // Bloques y cajas bajo el cursor se pintan como quads en `paint`.
        if cell.attrs.hidden
            || cell.ch == ' '
            || cell.ch == '\0'
            || drawn_glyph::drawn_glyph(cell.ch).is_some()
        {
            return None;
        }
        let mut text = String::from(cell.ch);
        for (column, extra) in &state.combining[cursor.line] {
            if *column == cursor.column {
                text.push(*extra);
            }
        }
        let mut glyph_font = self.metrics.font.clone();
        if cell.attrs.bold {
            glyph_font = glyph_font.bold();
        }
        if cell.attrs.italic {
            glyph_font = glyph_font.italic();
        }
        let run = TextRun {
            len: text.len(),
            font: glyph_font,
            color: self.metrics.palette.background,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = [run];
        let layout = window
            .text_system()
            .layout_line(&text, self.metrics.font_size, &runs, None);
        let width = if cell.attrs.wide { 2 } else { 1 };
        Some(GridRow::build(
            &text,
            &[(0, layout.as_ref())],
            &[(0, 0)],
            &runs,
            width,
        ))
    }
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout = window.request_layout(
            Style {
                size: Size::full(),
                ..Default::default()
            },
            std::iter::empty(),
            cx,
        );
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (cols, rows) = self.metrics.grid_for(bounds.size.width, bounds.size.height);

        let scale_factor = window.scale_factor();
        self.view.update(cx, |view, _| {
            view.observe_bounds(bounds, cols, rows, scale_factor)
        });

        let (visible, cursor) = {
            let state = self.state.borrow();
            (rows.min(state.rows), state.cursor)
        };
        let lines = self.shape_rows(visible, window);
        let preedit = self.shape_preedit(cursor, bounds.origin, window);
        let cursor_glyph = self.shape_cursor_glyph(window);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);

        PrepaintState {
            lines,
            preedit,
            cursor_glyph,
            rows,
            cols,
            origin: bounds.origin,
            hitbox,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        images::drop_evicted(&mut self.state.borrow_mut(), window);
        let state = self.state.borrow();
        // El cursor de ratón solo puede fijarse durante `paint`; se limita al
        // grid para no cambiarlo sobre overlays ni sobre el resto de la ventana.
        if !self.link_hover.is_empty() {
            window.set_cursor_style(CursorStyle::PointingHand, &prepaint.hitbox);
        } else if let Some(style) = state.mouse_cursor {
            window.set_cursor_style(style, &prepaint.hitbox);
        }
        let metrics = &self.metrics;
        let line_height = metrics.line_height;
        let rows = prepaint.rows.min(state.rows);
        let painter = GridPainter {
            origin: prepaint.origin,
            cols: prepaint.cols.min(state.cols),
            metrics,
        };

        window.paint_layer(bounds, |window| {
            // Fondo del grid: las celdas con color por defecto deben usar la
            // paleta del terminal aunque el contenedor tenga otro token.
            window.paint_quad(fill(bounds, metrics.palette.background));

            for row in 0..rows {
                painter.row_background(&state.cells[row], row, self.debug, window);
            }

            // Imágenes sobre los fondos y bajo selección, texto y cursor.
            images::paint_images(
                &state,
                rows,
                painter.origin,
                metrics.cell_width,
                line_height,
                window,
            );

            // Búsqueda bajo la selección: si coinciden, manda la selección.
            painter.search_matches(&state.search_matches, state.search_active, rows, window);

            if let Some(selection) = state.selection {
                for row in 0..rows {
                    painter.selection_row(selection, row, window);
                }
            }

            for row in 0..rows {
                painter.drawn_glyphs_row(&state.cells[row], row, window);
            }

            for (row, line) in &prepaint.lines {
                if *row >= rows {
                    continue;
                }
                let line_origin = point(painter.origin.x, painter.origin.y + line_height * *row);
                line.paint(line_origin, metrics, window);
            }

            for row in 0..rows {
                for link in &state.links[row] {
                    painter.hyperlink(link, row, window);
                }
            }
            for span in self.link_hover.iter().filter(|span| span.row < rows) {
                painter.link_hover(*span, window);
            }

            if let Some(cursor) = state.cursor
                && cursor.line < rows
                && cursor.column < painter.cols
            {
                let cell = state.cells[cursor.line].get(cursor.column);
                let wide = cell.is_some_and(|cell| cell.attrs.wide);
                painter.cursor(cursor, self.cursor, wide, window);
                // Bloque o caja bajo un cursor de bloque sólido: invertido, como el
                // glifo de `shape_cursor_glyph`.
                if let Some(glyph) = cell
                    .filter(|cell| !cell.attrs.hidden)
                    .and_then(|cell| drawn_glyph::drawn_glyph(cell.ch))
                    && self.cursor.focused
                    && self.cursor.visible
                    && self.preedit.is_empty()
                    && cursor.shape == CursorShape::Block
                {
                    painter.drawn(
                        glyph,
                        cursor.column,
                        cursor.line,
                        metrics.palette.background,
                        window,
                    );
                }
                if let Some(glyph) = &prepaint.cursor_glyph {
                    let origin = point(
                        painter.origin.x + metrics.cell_width * cursor.column,
                        painter.origin.y + line_height * cursor.line,
                    );
                    glyph.paint(origin, metrics, window);
                }
            }

            if let Some((line, origin)) = &prepaint.preedit {
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x, origin.y),
                        size(line.width().max(metrics.cell_width), line_height),
                    ),
                    metrics.palette.background.opacity(0.96),
                ));
                let _ = line.paint(*origin, line_height, TextAlign::Left, None, window, cx);
            }

            if let Some(scrollbar) = self.scrollbar {
                paint_scrollbar(
                    bounds,
                    rows,
                    state.display_offset,
                    state.history_size,
                    scrollbar,
                    metrics,
                    window,
                );
                if let Some(status) = &state.search_status
                    && state.history_size > 0
                {
                    paint_search_markers(bounds, rows, status, scrollbar, metrics, window);
                }
            }

            if state.bell_flash {
                window.paint_quad(fill(bounds, metrics.palette.cursor.opacity(0.06)));
            }

            if self.debug.row_lines {
                painter.row_lines(rows, window);
            }
        });
    }
}

impl IntoElement for TerminalElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
