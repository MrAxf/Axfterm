//! Traducción de los eventos del motor (`TerminalEvent`) a estado de la vista
//! y a señales para la app (`TerminalSignal`).

use super::TerminalView;
use crate::signal::{TerminalSignal, TerminalViewEvent};
use axf_core::TerminalEvent;
use axf_ui::gpui::{ClipboardItem, Context, CursorStyle};
use std::time::Duration;

/// Duración del destello visual de la campana.
const BELL_FLASH: Duration = Duration::from_millis(140);

impl TerminalView {
    /// Aplica los eventos de un frame. `had_output` indica que el frame trajo
    /// bytes del PTY (actividad para el detector de agentes).
    pub(super) fn handle_events(
        &mut self,
        events: Vec<TerminalEvent>,
        had_output: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let queued = self.signals.len();
        if had_output && !self.signals.contains(&TerminalSignal::Output) {
            self.signals.push(TerminalSignal::Output);
        }

        for event in events {
            match event {
                TerminalEvent::Title(title) => {
                    // El título es propiedad de la pestaña; la app decide el
                    // título de la ventana a partir de la pestaña enfocada.
                    let title = title.filter(|title| !title.is_empty());
                    if title != self.title {
                        self.title.clone_from(&title);
                        self.signals.push(TerminalSignal::TitleChanged(title));
                    }
                }
                TerminalEvent::Cwd(path) => {
                    if self.cwd.as_ref() != Some(&path) {
                        self.cwd = Some(path.clone());
                        self.signals.push(TerminalSignal::CwdChanged(path));
                    }
                }
                TerminalEvent::Bell => {
                    self.signals.push(TerminalSignal::Bell);
                    self.state.borrow_mut().bell_flash = true;
                    self.schedule_bell_clear(cx);
                }
                TerminalEvent::Attention(message) => {
                    self.signals.push(TerminalSignal::Notification(message));
                }
                TerminalEvent::ProgramStatus(status) => {
                    self.signals.push(TerminalSignal::ProgramStatus(status));
                }
                TerminalEvent::MouseCursor(shape) => {
                    // Se aplica en `paint` del elemento: GPUI solo acepta
                    // cambios de cursor durante el pintado.
                    self.state.borrow_mut().mouse_cursor = cursor_style_from_osc(&shape);
                }
                TerminalEvent::Clipboard(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                TerminalEvent::Exited(info) => {
                    self.signals.push(TerminalSignal::Exited(info));
                    let mut state = self.state.borrow_mut();
                    state.ended = true;
                    // EOF puede llegar después del código real; no borrarlo.
                    if info.is_some() || state.exited.is_none() {
                        state.exited = info;
                    }
                }
                TerminalEvent::Error(message) => self.error = Some(message),
                TerminalEvent::ImageAdded(image) => self.state.borrow_mut().add_image(image),
                TerminalEvent::ImagesEvicted(ids) => self.state.borrow_mut().evict_images(&ids),
            }
        }

        if self.signals.len() != queued {
            cx.emit(TerminalViewEvent::SignalsPending);
        }
    }

    fn schedule_bell_clear(&self, cx: &mut Context<'_, Self>) {
        let timer = cx.background_executor().timer(BELL_FLASH);
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |view, cx| {
                view.state.borrow_mut().bell_flash = false;
                cx.notify();
            });
        })
        .detach();
    }
}

/// Forma del puntero pedida con `OSC 22` (nombres CSS/X11 habituales).
/// `None` = cursor normal de la terminal (`default`, vacío o desconocido).
fn cursor_style_from_osc(shape: &str) -> Option<CursorStyle> {
    let style = match shape.trim().to_ascii_lowercase().as_str() {
        "text" | "ibeam" | "i-beam" => CursorStyle::IBeam,
        "pointer" | "hand" | "pointinghand" => CursorStyle::PointingHand,
        "crosshair" | "cross" => CursorStyle::Crosshair,
        "grab" | "openhand" | "move" => CursorStyle::OpenHand,
        "grabbing" | "closedhand" => CursorStyle::ClosedHand,
        "ew-resize" | "col-resize" | "e-resize" | "w-resize" => CursorStyle::ResizeLeftRight,
        "ns-resize" | "row-resize" | "n-resize" | "s-resize" => CursorStyle::ResizeUpDown,
        "nesw-resize" => CursorStyle::ResizeUpLeftDownRight,
        "nwse-resize" => CursorStyle::ResizeUpRightDownLeft,
        "default" | "arrow" => CursorStyle::Arrow,
        _ => return None,
    };
    Some(style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc22_maps_standard_cursor_names() {
        assert_eq!(
            cursor_style_from_osc("pointer"),
            Some(CursorStyle::PointingHand)
        );
        assert_eq!(cursor_style_from_osc("text"), Some(CursorStyle::IBeam));
        assert_eq!(
            cursor_style_from_osc("ew-resize"),
            Some(CursorStyle::ResizeLeftRight)
        );
        assert_eq!(cursor_style_from_osc("default"), Some(CursorStyle::Arrow));
        assert_eq!(cursor_style_from_osc(""), None);
        assert_eq!(cursor_style_from_osc("desconocido"), None);
    }
}
