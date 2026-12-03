//! Archivos soltados sobre la terminal: se pegan sus rutas citadas para la
//! shell del PTY.

use super::TerminalView;
use axf_core::{DropPathStyle, format_dropped_paths};
use axf_ui::gpui::{Context, ExternalPaths, Window};

impl TerminalView {
    pub(super) fn on_file_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let style = self
            .session
            .as_ref()
            .map(|session| DropPathStyle::for_program(session.program()))
            .unwrap_or_default();
        let text = format_dropped_paths(paths.paths(), style);
        if text.is_empty() {
            return;
        }
        self.drag_hover = false;
        window.focus(&self.focus, cx);
        self.paste(&text, cx);
    }
}
