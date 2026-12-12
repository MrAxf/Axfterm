//! Imágenes en línea: kitty graphics (principal) y Sixel (respaldo).
//!
//! alacritty no conoce imágenes, así que las secuencias se recortan del flujo
//! antes de vte ([`splitter`]), se decodifican a BGRA y se anclan al grid con
//! celdas de relleno: espacios que llevan un hipervínculo interno
//! `axf-img:<id>/<fila>/<col0>/<ancho>x<alto>` ([`placement`]). Esas celdas se
//! desplazan con el scroll, caen del historial, se borran con `ED`/`EL` y las
//! pisa el texto como cualquier otra, sin estado paralelo que mantener. El
//! frame las publica como [`ImageSpan`] y la vista pinta cada tramo recortando
//! la imagen. Las colocaciones virtuales de kitty (`U=1`) no usan relleno: la
//! TUI escribe placeholders U+10EEEE y el frame los traduce a tramos.
//!
//! - [`splitter`]: separa Sixel, kitty y consultas CSI del texto.
//! - [`sixel`]: decodificador Sixel.
//! - [`kitty`]: protocolo kitty graphics (transmitir, mostrar, borrar, consultar).
//! - [`decode`]: base64, zlib y PNG a BGRA.
//! - [`placement`]: celdas de relleno y cursor tras la imagen.
//! - [`store`]: imágenes conocidas, envío a la UI y recolección por memoria.
//! - [`queries`]: respuestas a `CSI 16 t` y XTSMGRAPHICS.

mod decode;
mod kitty;
pub(crate) mod placement;

pub(crate) use kitty::placeholder::{PLACEHOLDER, is_diacritic as is_placeholder_diacritic};
mod queries;
mod sixel;
pub(crate) mod splitter;
mod store;

use crate::engine::TerminalEvent;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::{Term, TermMode};
use placement::{CursorAfter, Placement};
use splitter::Segment;
use std::sync::Arc;
use store::ImageStore;

/// Identificador interno de una imagen, único por terminal.
pub type ImageId = u64;

/// Memoria por defecto para imágenes de una terminal.
pub const DEFAULT_IMAGE_MEMORY: usize = 128 * 1024 * 1024;

/// Tope de píxeles de una imagen decodificada (64 MiB en BGRA).
pub(crate) const MAX_PIXELS: usize = 16 * 1024 * 1024;

/// Tope de cada lado de una imagen, en píxeles.
pub(crate) const MAX_SIDE: u32 = 10_000;

/// Opciones de imágenes del motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphicsConfig {
    /// Acepta Sixel y kitty graphics y los anuncia en DA1.
    pub enabled: bool,
    /// Memoria máxima de imágenes por terminal, en bytes.
    pub memory_limit: usize,
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            memory_limit: DEFAULT_IMAGE_MEMORY,
        }
    }
}

/// Píxeles de una imagen nueva, en BGRA sin premultiplicar.
#[derive(Clone, PartialEq, Eq)]
pub struct ImagePixels {
    /// Identificador interno.
    pub id: ImageId,
    /// Ancho en píxeles.
    pub width: u32,
    /// Alto en píxeles.
    pub height: u32,
    /// `width * height * 4` bytes, fila a fila.
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for ImagePixels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ImagePixels")
            .field("id", &self.id)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// Tramo de una fila del viewport cubierto por una imagen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageSpan {
    /// Columna inicial (inclusive).
    pub start: usize,
    /// Columna final (exclusive).
    pub end: usize,
    /// Imagen.
    pub id: ImageId,
    /// Fila de celdas de la imagen que ocupa esta fila (0 = la primera).
    pub tile_row: usize,
    /// Columna donde empieza la imagen.
    pub col0: usize,
    /// Ancho mostrado, en píxeles de dispositivo.
    pub width: u32,
    /// Alto mostrado, en píxeles de dispositivo.
    pub height: u32,
}

/// Tamaño de celda en píxeles de dispositivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellPixels {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) cols: usize,
    pub(crate) rows: usize,
}

/// Imagen decodificada antes de entrar en el almacén.
#[derive(Debug)]
pub(crate) struct Decoded {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
}

/// Efectos de una secuencia de imagen sobre el motor.
#[derive(Default)]
pub(crate) struct Outcome {
    /// Respuestas para el PTY.
    pub(crate) replies: Vec<Vec<u8>>,
    /// Eventos para la UI.
    pub(crate) events: Vec<TerminalEvent>,
    /// El grid cambió fuera del seguimiento de damage de alacritty.
    pub(crate) damaged: bool,
}

/// Estado de imágenes de una terminal.
pub(crate) struct Graphics {
    config: GraphicsConfig,
    store: ImageStore,
    kitty: kitty::KittyState,
}

impl Graphics {
    pub(crate) fn new(config: GraphicsConfig) -> Self {
        Self {
            config,
            store: ImageStore::new(config.memory_limit),
            kitty: kitty::KittyState::default(),
        }
    }

    /// Tramos de imagen de una fila: celdas de relleno (Sixel, kitty) y
    /// placeholders Unicode de colocaciones virtuales kitty.
    pub(crate) fn row_spans(
        &self,
        row: &alacritty_terminal::grid::Row<alacritty_terminal::term::cell::Cell>,
        cols: usize,
    ) -> Vec<ImageSpan> {
        let mut spans = placement::row_spans(row, cols);
        spans.extend(kitty::placeholder::row_spans(row, cols, |id| {
            self.kitty.virtual_placement(id)
        }));
        spans.sort_by_key(|span| span.start);
        spans
    }

    /// Aplica un segmento que no es texto.
    pub(crate) fn handle<L: EventListener>(
        &mut self,
        segment: Segment<'_>,
        term: &mut Term<L>,
        cell: CellPixels,
    ) -> Outcome {
        let mut outcome = Outcome::default();
        match segment {
            Segment::Text(_) => {}
            Segment::Query(query) => {
                if let Some(reply) = queries::reply(query, cell, self.config.enabled) {
                    outcome.replies.push(reply);
                }
            }
            Segment::Sixel(data) => {
                if self.config.enabled {
                    self.sixel(&data, term, cell, &mut outcome);
                }
            }
            Segment::Kitty(data) => {
                if self.config.enabled {
                    let mut context = kitty::Context {
                        store: &mut self.store,
                        term,
                        cell,
                        outcome: &mut outcome,
                    };
                    self.kitty.handle(&data, &mut context);
                }
            }
        }
        let protected = self.kitty.stored_images();
        let evicted = self.store.collect(term, &protected);
        if !evicted.is_empty() {
            self.kitty.forget(&evicted);
            outcome.events.push(TerminalEvent::ImagesEvicted(evicted));
        }
        outcome
    }

    /// Coloca una imagen Sixel. Los parámetros del DCS se ignoran: lo que no
    /// se pinta queda transparente y deja ver el fondo, como en xterm.
    fn sixel<L: EventListener>(
        &mut self,
        data: &[u8],
        term: &mut Term<L>,
        cell: CellPixels,
        outcome: &mut Outcome,
    ) {
        let Some(image) = sixel::decode(data) else {
            return;
        };
        let (width, height) = (image.width, image.height);
        let id = self.store.insert(image, alt_screen(term));
        let placement = Placement::sized(id, width, height, cell, CursorAfter::SixelBottom);
        placement::place(term, &placement);
        self.store.placed(id, alt_screen(term));
        if let Some(pixels) = self.store.announce(id) {
            outcome
                .events
                .push(TerminalEvent::ImageAdded(Arc::new(pixels)));
        }
        outcome.damaged = true;
    }
}

/// Si la pantalla alternativa está activa.
pub(crate) fn alt_screen<L>(term: &Term<L>) -> bool {
    term.mode().contains(TermMode::ALT_SCREEN)
}
