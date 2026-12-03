//! Captura de un atajo en la fila de una acción.
//!
//! Mientras se captura, un interceptor de teclas de la app recibe la
//! pulsación antes que cualquier binding: así `Ctrl+Shift+T` se asigna en
//! vez de abrir una terminal. `Esc` sin modificadores cancela.

use axf_ui::gpui::{Context, Keystroke, Subscription};

use super::SettingsView;
use crate::keymap::host_os;

/// Captura activa.
pub(super) struct Capture {
    /// Acción que recibe el atajo.
    pub(super) action: &'static str,
    _intercept: Subscription,
}

impl SettingsView {
    /// Empieza a escuchar la próxima combinación para `action`.
    pub(super) fn begin_capture(&mut self, action: &'static str, cx: &mut Context<'_, Self>) {
        let view = cx.entity().downgrade();
        let intercept = cx.intercept_keystrokes(move |event, _, cx| {
            let Some(view) = view.upgrade() else {
                return;
            };
            if view.read(cx).capture.is_none() {
                return;
            }
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            view.update(cx, |this, cx| this.capture_keystroke(&keystroke, cx));
        });
        self.capture = Some(Capture {
            action,
            _intercept: intercept,
        });
        self.shortcut_error = None;
        cx.notify();
    }

    /// Deja de capturar sin cambiar nada.
    pub(super) fn cancel_capture(&mut self, cx: &mut Context<'_, Self>) {
        if self.capture.take().is_some() {
            cx.notify();
        }
    }

    fn capture_keystroke(&mut self, keystroke: &Keystroke, cx: &mut Context<'_, Self>) {
        if keystroke.is_modifier_key() {
            return;
        }
        let Some(action) = self.capture.as_ref().map(|capture| capture.action) else {
            return;
        };
        if keystroke.key == "escape" && !keystroke.modifiers.modified() {
            self.cancel_capture(cx);
            return;
        }
        match self
            .draft
            .set_binding(action, &chord_from_keystroke(keystroke))
        {
            Ok(()) => {
                self.capture = None;
                self.shortcut_error = None;
            }
            // Se sigue capturando para que el usuario pruebe otra combinación.
            Err(message) => self.shortcut_error = Some(message),
        }
        cx.notify();
    }
}

/// `Keystroke` → atajo en sintaxis GPUI (`ctrl-shift-t`).
pub(super) fn chord_from_keystroke(keystroke: &Keystroke) -> String {
    keystroke.unparse(host_os()).to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystrokes_round_trip_to_chords() {
        for chord in ["ctrl-shift-t", "alt-1", "ctrl-alt-left", "f11"] {
            let keystroke = Keystroke::parse(chord).expect("atajo válido");
            assert_eq!(chord_from_keystroke(&keystroke), chord);
        }
    }
}
