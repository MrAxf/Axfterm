//! Imágenes conocidas por una terminal y su recolección por memoria.
//!
//! El almacén guarda los píxeles solo hasta que la imagen se muestra por
//! primera vez: entonces viajan a la UI en `TerminalEvent::ImageAdded` y aquí
//! queda el tamaño. La UI suelta su textura cuando el motor publica
//! `ImagesEvicted`.
//!
//! Una imagen está viva mientras alguna celda de relleno la nombre. El grid
//! inactivo no se puede leer: mientras la pantalla alternativa está activa, las
//! imágenes colocadas en la principal se tratan como vivas.

use super::placement::{all_lines, find_images};
use super::{Decoded, ImageId, ImagePixels, alt_screen};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::Term;
use std::collections::{HashMap, HashSet, VecDeque};

/// Imágenes a partir de las que se revisa el grid aunque sobre memoria.
const SWEEP_THRESHOLD: usize = 16;

struct Entry {
    width: u32,
    height: u32,
    /// Bytes que cuenta para el presupuesto.
    bytes: usize,
    /// Píxeles aún no enviados a la UI.
    pending: Option<Vec<u8>>,
    /// Colocada en la pantalla alternativa.
    alt: bool,
}

/// Almacén de imágenes de una terminal.
pub(crate) struct ImageStore {
    entries: HashMap<ImageId, Entry>,
    /// Orden de inserción, para expulsar primero las más antiguas.
    order: VecDeque<ImageId>,
    bytes: usize,
    budget: usize,
    next_id: ImageId,
    /// Hubo inserciones desde la última revisión.
    dirty: bool,
}

impl ImageStore {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            budget,
            next_id: 1,
            dirty: false,
        }
    }

    /// Guarda una imagen decodificada y devuelve su id.
    pub(crate) fn insert(&mut self, image: Decoded, alt: bool) -> ImageId {
        let id = self.next_id;
        self.next_id += 1;
        let bytes = image.bgra.len();
        self.entries.insert(
            id,
            Entry {
                width: image.width,
                height: image.height,
                bytes,
                pending: Some(image.bgra),
                alt,
            },
        );
        self.order.push_back(id);
        self.bytes += bytes;
        self.dirty = true;
        id
    }

    /// Tamaño de una imagen conocida.
    pub(crate) fn size(&self, id: ImageId) -> Option<(u32, u32)> {
        self.entries
            .get(&id)
            .map(|entry| (entry.width, entry.height))
    }

    /// Marca dónde se colocó la imagen por última vez.
    pub(crate) fn placed(&mut self, id: ImageId, alt: bool) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.alt = alt;
        }
    }

    /// Píxeles para la UI la primera vez que se muestra la imagen.
    pub(crate) fn announce(&mut self, id: ImageId) -> Option<ImagePixels> {
        let entry = self.entries.get_mut(&id)?;
        let bgra = entry.pending.take()?;
        Some(ImagePixels {
            id,
            width: entry.width,
            height: entry.height,
            bgra,
        })
    }

    /// Expulsa las imágenes muertas y, si aún sobra memoria, las protegidas
    /// más antiguas. Nunca expulsa una imagen visible en el grid.
    ///
    /// `protected` son las imágenes que kitty guarda para colocarlas después.
    /// Devuelve las expulsadas que la UI ya conocía o no.
    pub(crate) fn collect<L: EventListener>(
        &mut self,
        term: &Term<L>,
        protected: &HashSet<ImageId>,
    ) -> Vec<ImageId> {
        let over_budget = self.bytes > self.budget;
        if !self.dirty || (self.entries.len() < SWEEP_THRESHOLD && !over_budget) {
            return Vec::new();
        }
        self.dirty = false;

        let in_alt = alt_screen(term);
        let mut live = live_images(term);
        if in_alt {
            // La pantalla principal no se puede leer: lo que se colocó allí
            // sigue vivo hasta volver.
            live.extend(
                self.entries
                    .iter()
                    .filter(|(_, entry)| !entry.alt)
                    .map(|(id, _)| *id),
            );
        }

        let mut evicted = Vec::new();
        for id in self.order.iter().copied() {
            if !live.contains(&id) && !protected.contains(&id) {
                evicted.push(id);
            }
        }
        for id in &evicted {
            self.remove(*id);
        }
        if self.bytes > self.budget {
            let oldest: Vec<ImageId> = self
                .order
                .iter()
                .copied()
                .filter(|id| !live.contains(id))
                .collect();
            for id in oldest {
                if self.bytes <= self.budget {
                    break;
                }
                self.remove(id);
                evicted.push(id);
            }
        }
        evicted
    }

    fn remove(&mut self, id: ImageId) {
        if let Some(entry) = self.entries.remove(&id) {
            self.bytes -= entry.bytes;
        }
        self.order.retain(|other| *other != id);
    }
}

/// Ids de imagen con alguna celda en el grid activo (historial incluido).
fn live_images<L>(term: &Term<L>) -> HashSet<ImageId> {
    find_images(term, all_lines(term), |_| true)
}
