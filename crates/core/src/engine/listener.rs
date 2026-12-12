//! Puente de eventos de alacritty: respuestas al PTY (DSR, tamaño, colores) y
//! eventos de título y campana hacia la UI.

use super::TerminalEvent;
use crate::palette::AnsiPalette;
use crate::pty::PtyWriter;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::vte::ansi::Rgb as VteRgb;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Respuesta DA1 de alacritty.
const PRIMARY_DA_ALACRITTY: &str = "[?6c";

/// DA1 de Axfterm con imágenes: VT220 (62), Sixel (4) y color ANSI (22).
const PRIMARY_DA_SIXEL: &str = "[?62;4;22c";

/// Tamaño del grid y de la celda para responder a `CSI 14t/18t`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowMetrics {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) cell_width: u16,
    pub(crate) cell_height: u16,
}

/// Receptor de eventos de `Term`; vive en el hilo parser.
#[derive(Clone)]
pub(crate) struct Listener {
    pub(crate) writer: PtyWriter,
    pub(crate) metrics: Arc<Mutex<WindowMetrics>>,
    pub(crate) palette: AnsiPalette,
    pub(crate) events: Rc<RefCell<Vec<TerminalEvent>>>,
    /// DA1 anuncia Sixel (atributo 4) si las imágenes están activas.
    pub(crate) advertise_sixel: bool,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => {
                // alacritty contesta DA1 como VT102 (`?6c`); con imágenes se
                // anuncia un VT220 con Sixel para que las aplicaciones lo usen.
                let text = if self.advertise_sixel && text == PRIMARY_DA_ALACRITTY {
                    PRIMARY_DA_SIXEL
                } else {
                    text.as_str()
                };
                let _ = self.writer.write(text.as_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                let metrics = match self.metrics.lock() {
                    Ok(metrics) => *metrics,
                    Err(poisoned) => *poisoned.into_inner(),
                };
                let reply = format(WindowSize {
                    num_lines: metrics.rows.min(usize::from(u16::MAX)) as u16,
                    num_cols: metrics.cols.min(usize::from(u16::MAX)) as u16,
                    cell_width: metrics.cell_width,
                    cell_height: metrics.cell_height,
                });
                let _ = self.writer.write(reply.as_bytes());
            }
            Event::ColorRequest(index, format) => {
                let color = self.palette.named(index);
                let reply = format(VteRgb {
                    r: color.r,
                    g: color.g,
                    b: color.b,
                });
                let _ = self.writer.write(reply.as_bytes());
            }
            Event::Title(title) => self
                .events
                .borrow_mut()
                .push(TerminalEvent::Title(Some(title))),
            Event::ResetTitle => self.events.borrow_mut().push(TerminalEvent::Title(None)),
            Event::Bell => self.events.borrow_mut().push(TerminalEvent::Bell),
            _ => {}
        }
    }
}
