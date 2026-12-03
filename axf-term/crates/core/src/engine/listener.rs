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
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => {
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
