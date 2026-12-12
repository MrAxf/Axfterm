//! Teclado: teclas sin binding al PTY, acciones de la terminal y portapapeles.
//!
//! Los bindings de la app se resuelven antes de `on_key_down`; aquí solo
//! llegan teclas que pertenecen a la terminal.

use super::TerminalView;
use crate::input;
use crate::{CopySelection, PasteSelection, SendBacktab, SendTab};
use axf_ui::gpui::{Context, KeyDownEvent, Window};

impl TerminalView {
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // Defensa en profundidad: con un overlay enfocado, nada va al PTY.
        if event.keystroke.modifiers.platform || !self.focus.is_focused(window) {
            return;
        }
        self.blink.reset(std::time::Instant::now());

        if self.hints.is_some() {
            self.hint_key_down(event, cx);
            return;
        }

        // Diagnóstico: F12 vuelca el grid cuando `AXFTERM_TRACE_CELLS` está
        // activo. No se reenvía al PTY para no alterar la TUI observada.
        if self.debug.trace_cells
            && event.keystroke.key == "f12"
            && !event.keystroke.modifiers.modified()
        {
            if let Some(parser) = &self.parser {
                parser.dump();
            }
            return;
        }

        // Fallback si el host no registró los keybindings de copiar/pegar.
        // En la app, la acción se resuelve antes y este bloque no se ejecuta.
        if event.keystroke.modifiers.control && event.keystroke.modifiers.shift {
            match event.keystroke.key.as_str() {
                "v" => {
                    self.paste_from_clipboard(cx);
                    return;
                }
                "c" => {
                    if let Some(parser) = &self.parser {
                        parser.copy_selection();
                    }
                    return;
                }
                _ => {}
            }
        }

        // Los caracteres imprimibles llegan por el manejador de texto (IME):
        // si además los escribiéramos aquí, cada tecla se duplicaría. Las
        // teclas de control y las secuencias van por `input::encode`.
        if input::is_text_input(&event.keystroke) {
            return;
        }

        let mode = self.state.borrow().mode;
        let bytes = input::encode(&event.keystroke, event.prefer_character_input, mode);
        if bytes.is_empty() {
            return;
        }
        cx.stop_propagation();
        self.scroll_to_bottom();
        self.clear_selection();
        self.write(&bytes);
        cx.notify();
    }

    pub(super) fn copy_action(
        &mut self,
        _: &CopySelection,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) {
        if let Some(parser) = &self.parser {
            parser.copy_selection();
        }
    }

    pub(super) fn paste_action(
        &mut self,
        _: &PasteSelection,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.paste_from_clipboard(cx);
    }

    pub(super) fn tab_action(&mut self, _: &SendTab, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.send_key_bytes(b"\t", cx);
    }

    pub(super) fn backtab_action(
        &mut self,
        _: &SendBacktab,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.send_key_bytes(b"\x1b[Z", cx);
    }

    fn send_key_bytes(&mut self, bytes: &[u8], cx: &mut Context<'_, Self>) {
        self.scroll_to_bottom();
        self.clear_selection();
        self.write(bytes);
        cx.notify();
    }

    fn paste_from_clipboard(&mut self, cx: &mut Context<'_, Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(text) = item.text() else {
            return;
        };
        self.paste(&text, cx);
    }
}
