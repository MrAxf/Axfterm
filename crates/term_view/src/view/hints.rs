//! Modo pistas (`terminal.select_link`): una etiqueta de una o dos letras
//! sobre cada enlace visible. La letra lo abre y `Mayús`+letra lo copia.
//!
//! Las letras llegan por el manejador de texto (IME) igual que al escribir;
//! mientras el modo está activo no se reenvía nada al PTY.

use super::TerminalView;
use super::links::FoundLink;
use crate::SelectLink;
use crate::links::{CellSpan, LinkKind};
use crate::signal::LinkTarget;
use axf_ui::gpui::{ClipboardItem, Context, KeyDownEvent, Window};

/// Letras de las etiquetas, de más a menos cómodas.
const ALPHABET: &[char] = &[
    'a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p',
    'z', 'x', 'c', 'v', 'b', 'n', 'm',
];

/// Tope de enlaces etiquetados (todas las etiquetas de dos letras).
const MAX_HINTS: usize = 26 * 26;

/// Un enlace del modo pistas.
#[derive(Clone, Debug)]
pub(crate) struct Hint {
    pub(crate) spans: Vec<CellSpan>,
    kind: LinkKind,
    /// `None` mientras la ruta se comprueba o si no existe.
    target: Option<LinkTarget>,
    /// Etiqueta asignada (solo a los enlaces con destino).
    pub(crate) label: String,
}

/// Estado del modo pistas.
#[derive(Clone, Debug, Default)]
pub(crate) struct HintMode {
    pub(crate) hints: Vec<Hint>,
    /// Letras tecleadas hasta ahora.
    pub(crate) typed: String,
}

impl HintMode {
    /// Etiquetas visibles: las que empiezan por lo tecleado.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &Hint> {
        self.hints
            .iter()
            .filter(|hint| !hint.label.is_empty() && hint.label.starts_with(&self.typed))
    }
}

/// Etiquetas para `count` enlaces: una letra si caben, si no dos.
pub(crate) fn labels(count: usize) -> Vec<String> {
    if count <= ALPHABET.len() {
        return ALPHABET[..count].iter().map(char::to_string).collect();
    }
    ALPHABET
        .iter()
        .flat_map(|first| {
            ALPHABET
                .iter()
                .map(move |second| format!("{first}{second}"))
        })
        .take(count)
        .collect()
}

impl TerminalView {
    /// Entra en el modo pistas sobre los enlaces visibles.
    pub fn start_link_hints(&mut self, cx: &mut Context<'_, Self>) {
        let found: Vec<FoundLink> = self.links_in_view();
        let mut hints = Vec::with_capacity(found.len().min(MAX_HINTS));
        for link in found.into_iter().take(MAX_HINTS) {
            let target = self.link_target(&link.kind, cx);
            hints.push(Hint {
                spans: link.spans,
                kind: link.kind,
                target,
                label: String::new(),
            });
        }
        self.hover_link = None;
        self.hints = Some(HintMode {
            hints,
            typed: String::new(),
        });
        self.assign_hint_labels();
        cx.notify();
    }

    pub(super) fn select_link_action(
        &mut self,
        _: &SelectLink,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.hints.is_some() {
            self.cancel_hints(cx);
        } else {
            self.start_link_hints(cx);
        }
    }

    /// Sale del modo pistas.
    pub(super) fn cancel_hints(&mut self, cx: &mut Context<'_, Self>) {
        if self.hints.take().is_some() {
            cx.notify();
        }
    }

    /// Completa los destinos que ya se comprobaron y reasigna etiquetas.
    pub(super) fn refresh_hints(&mut self, cx: &mut Context<'_, Self>) {
        let Some(mut mode) = self.hints.take() else {
            return;
        };
        let mut changed = false;
        for hint in &mut mode.hints {
            if hint.target.is_none() {
                hint.target = self.link_target(&hint.kind, cx);
                changed |= hint.target.is_some();
            }
        }
        self.hints = Some(mode);
        if changed {
            self.assign_hint_labels();
            cx.notify();
        }
    }

    fn assign_hint_labels(&mut self) {
        let Some(mode) = &mut self.hints else {
            return;
        };
        let count = mode
            .hints
            .iter()
            .filter(|hint| hint.target.is_some())
            .count();
        let mut labels = labels(count).into_iter();
        for hint in &mut mode.hints {
            hint.label = if hint.target.is_some() {
                labels.next().unwrap_or_default()
            } else {
                String::new()
            };
        }
    }

    /// Tecla en modo pistas: `Esc` sale; las letras llegan como texto
    /// (`hint_text`); cualquier otra tecla sale sin llegar al PTY.
    pub(super) fn hint_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        let letter = keystroke.key.chars().count() == 1
            && keystroke.key.chars().all(|ch| ch.is_ascii_alphabetic())
            && !keystroke.modifiers.control
            && !keystroke.modifiers.alt;
        if letter {
            // Llega por el manejador de texto.
            return;
        }
        if keystroke.key == "backspace" {
            if let Some(mode) = &mut self.hints {
                mode.typed.pop();
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !matches!(keystroke.key.as_str(), "shift" | "control" | "alt") {
            cx.stop_propagation();
            self.cancel_hints(cx);
        }
    }

    /// Texto tecleado en modo pistas: filtra etiquetas y, al completar una,
    /// abre (minúscula) o copia (mayúscula) su enlace.
    pub(super) fn hint_text(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        for ch in text.chars() {
            let Some(mode) = &mut self.hints else {
                return;
            };
            if !ch.is_ascii_alphabetic() {
                self.cancel_hints(cx);
                return;
            }
            let copy = ch.is_ascii_uppercase();
            mode.typed.push(ch.to_ascii_lowercase());
            let exact = mode
                .hints
                .iter()
                .find(|hint| !hint.label.is_empty() && hint.label == mode.typed)
                .and_then(|hint| hint.target.clone());
            if let Some(target) = exact {
                self.hints = None;
                if copy {
                    cx.write_to_clipboard(ClipboardItem::new_string(target_text(&target)));
                    cx.notify();
                } else {
                    self.emit_open(target, false, cx);
                }
                return;
            }
            if mode.visible().next().is_none() {
                self.cancel_hints(cx);
                return;
            }
        }
        cx.notify();
    }
}

/// Texto que se copia de un enlace: la URL o la ruta con su posición.
fn target_text(target: &LinkTarget) -> String {
    match target {
        LinkTarget::Url(url) => url.clone(),
        LinkTarget::Path {
            path, line, column, ..
        } => {
            let mut text = path.display().to_string();
            if let Some(line) = line {
                text.push_str(&format!(":{line}"));
                if let Some(column) = column {
                    text.push_str(&format!(":{column}"));
                }
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_use_one_letter_when_they_fit() {
        assert_eq!(labels(3), ["a", "s", "d"]);
        assert_eq!(labels(26).len(), 26);
        let many = labels(30);
        assert_eq!(many.len(), 30);
        assert!(many.iter().all(|label| label.len() == 2));
        assert_eq!(many[0], "aa");
        assert_eq!(labels(0), Vec::<String>::new());
    }

    #[test]
    fn copied_text_keeps_the_position() {
        let target = LinkTarget::Path {
            path: "a.rs".into(),
            line: Some(3),
            column: Some(9),
            is_dir: false,
        };
        assert_eq!(target_text(&target), "a.rs:3:9");
        assert_eq!(
            target_text(&LinkTarget::Url("https://a.test".into())),
            "https://a.test"
        );
    }
}
