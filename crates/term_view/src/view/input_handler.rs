//! IME: `EntityInputHandler` (preedit + commit) y el elemento ancla que lo
//! registra en la ventana mientras la terminal tiene el foco.
//!
//! En Windows, AltGr y las teclas muertas no se escriben desde `on_key_down`;
//! el carácter final llega aquí por `replace_text_in_range`.

use super::TerminalView;
use axf_core::{CursorShape, CursorSnapshot};
use axf_ui::gpui::{
    App, Bounds, ClipboardItem, Context, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Point, Style, UTF16Selection, Window, point, size,
};
use std::ops::Range;

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> Option<String> {
        self.ime.text_for_range(range)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> Option<UTF16Selection> {
        self.ime.marked_range().map(|range| UTF16Selection {
            range,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> Option<Range<usize>> {
        self.ime.marked_range()
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.ime.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // Un manejador de texto obsoleto (p. ej. justo al abrir la paleta,
        // antes del siguiente frame) no debe escribir en el PTY.
        if !self.focus.is_focused(window) {
            return;
        }
        // En modo pistas las letras eligen un enlace y no van al PTY.
        if self.hints.is_some() {
            self.ime.clear();
            self.hint_text(text, cx);
            return;
        }
        let bytes = self.ime.commit(text);
        if !bytes.is_empty() {
            self.scroll_to_bottom();
            self.clear_selection();
            self.write(&bytes);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.focus.is_focused(window) {
            return;
        }
        self.ime.set_preedit(new_text);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let Some(geometry) = self.geometry else {
            return Some(element_bounds);
        };
        let state = self.state.borrow();
        let cursor = state.cursor.or_else(|| {
            state.rows.checked_sub(1).map(|line| CursorSnapshot {
                line,
                column: 0,
                shape: CursorShape::Block,
            })
        })?;
        let origin = point(
            geometry.origin.x + geometry.cell_width * cursor.column,
            geometry.origin.y + geometry.line_height * cursor.line,
        );
        Some(Bounds::new(
            origin,
            size(geometry.cell_width, geometry.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> Option<usize> {
        None
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let Some(text) = item.text() else {
            return;
        };
        TerminalView::paste(self, &text, cx);
    }
}

/// Elemento invisible que registra el manejador de texto de la vista.
pub(super) struct ImeAnchor {
    pub(super) focus: FocusHandle,
    pub(super) view: Entity<TerminalView>,
}

impl Element for ImeAnchor {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        let layout = window.request_layout(Style::default(), std::iter::empty(), cx);
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(window.bounds(), self.view.clone()),
            cx,
        );
    }
}

impl IntoElement for ImeAnchor {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
