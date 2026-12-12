//! Protocolo kitty graphics: transmitir (`a=t`), transmitir y mostrar
//! (`a=T`), mostrar una imagen guardada (`a=p`), borrar (`a=d`) y consultar
//! (`a=q`).
//!
//! Soporta datos directos en base64 (`t=d`), ficheros (`t=f`) y ficheros
//! temporales (`t=t`), RGB, RGBA y PNG, zlib (`o=z`), transmisión por trozos
//! (`m=1`), escalado a celdas (`c`, `r`), recorte (`x`, `y`, `w`, `h`) al
//! transmitir, `C=1` y colocaciones virtuales (`U=1`) que se muestran con
//! placeholders Unicode (ver [`placeholder`]). Sin animación.

mod command;
pub(crate) mod placeholder;

use super::decode::{self, DecodeError};
use super::placement::{self, CursorAfter, Placement};
use super::splitter::SEQUENCE_LIMIT;
use super::store::ImageStore;
use super::{CellPixels, Decoded, ImageId, Outcome, alt_screen};
use crate::engine::TerminalEvent;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::Term;
use command::Command;
use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Seek as _};
use std::sync::Arc;

/// Primer id que asigna el terminal a una imagen pedida por número (`I`).
const AUTO_ID_START: u32 = 1 << 24;

/// Lo que necesita un comando del resto del motor.
pub(crate) struct Context<'a, L: EventListener> {
    pub(crate) store: &'a mut ImageStore,
    pub(crate) term: &'a mut Term<L>,
    pub(crate) cell: CellPixels,
    pub(crate) outcome: &'a mut Outcome,
}

/// Transmisión por trozos en curso.
struct Pending {
    command: Command,
    payload: Vec<u8>,
}

/// Estado kitty de una terminal.
#[derive(Default)]
pub(crate) struct KittyState {
    pending: Option<Pending>,
    /// Id kitty → imagen del almacén.
    images: HashMap<u32, ImageId>,
    /// Número (`I`) → id kitty asignado.
    numbers: HashMap<u32, u32>,
    next_auto_id: u32,
    /// Id kitty → colocación virtual (`U=1`).
    virtuals: HashMap<u32, VirtualPlacement>,
}

/// Colocación virtual: la imagen se muestra donde la TUI escriba
/// placeholders U+10EEEE con su id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VirtualPlacement {
    pub(crate) image: ImageId,
    /// Celdas del recuadro.
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    /// Tamaño mostrado en píxeles de dispositivo.
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl KittyState {
    /// Imágenes guardadas para mostrarlas más tarde.
    pub(crate) fn stored_images(&self) -> HashSet<ImageId> {
        self.images
            .values()
            .copied()
            .chain(self.virtuals.values().map(|placement| placement.image))
            .collect()
    }

    /// Olvida las imágenes que el almacén expulsó.
    pub(crate) fn forget(&mut self, evicted: &[ImageId]) {
        self.images.retain(|_, id| !evicted.contains(id));
        self.virtuals
            .retain(|_, placement| !evicted.contains(&placement.image));
    }

    /// Colocación virtual de la imagen kitty `kitty_id`.
    pub(crate) fn virtual_placement(&self, kitty_id: u32) -> Option<VirtualPlacement> {
        self.virtuals.get(&kitty_id).copied()
    }

    /// Procesa el contenido de un `ESC _ G ... ESC \`.
    pub(crate) fn handle<L: EventListener>(&mut self, data: &[u8], context: &mut Context<'_, L>) {
        let (command, payload) = command::parse(data);
        if let Some(pending) = self.pending.as_mut() {
            // Trozo siguiente: solo cuentan `m` y la carga.
            if pending.payload.len() + payload.len() > SEQUENCE_LIMIT {
                let pending = self.pending.take();
                if let Some(pending) = pending {
                    let error = DecodeError::new("EFBIG", "transmisión demasiado grande");
                    respond(&pending.command, pending.command.id, Err(error), context);
                }
                return;
            }
            pending.payload.extend_from_slice(payload);
            if command.more {
                return;
            }
            if let Some(pending) = self.pending.take() {
                self.execute(pending.command, &pending.payload, context);
            }
            return;
        }
        if command.more && matches!(command.action, b't' | b'T' | b'q') {
            self.pending = Some(Pending {
                command,
                payload: payload.to_vec(),
            });
            return;
        }
        self.execute(command, payload, context);
    }

    fn execute<L: EventListener>(
        &mut self,
        command: Command,
        payload: &[u8],
        context: &mut Context<'_, L>,
    ) {
        match command.action {
            b't' | b'T' | b'q' => self.transmit(&command, payload, context),
            b'p' => self.display_stored(&command, context),
            b'd' => self.delete(&command, context),
            _ => {
                let error = DecodeError::new("EINVAL", "acción desconocida");
                respond(&command, command.id, Err(error), context);
            }
        }
    }

    fn transmit<L: EventListener>(
        &mut self,
        command: &Command,
        payload: &[u8],
        context: &mut Context<'_, L>,
    ) {
        let image = load(command, payload);
        if command.action == b'q' {
            respond(command, command.id, image.map(|_| ()), context);
            return;
        }
        let image = match image {
            Ok(image) => decode::crop(
                image,
                command.source_x,
                command.source_y,
                command.source_width,
                command.source_height,
            ),
            Err(error) => {
                respond(command, command.id, Err(error), context);
                return;
            }
        };
        let kitty_id = self.kitty_id(command);
        if command.action == b't' && kitty_id == 0 {
            // Sin id ni número nadie podrá mostrarla.
            return;
        }
        let id = context.store.insert(image, alt_screen(context.term));
        if kitty_id != 0 {
            self.images.insert(kitty_id, id);
        }
        if command.action == b'T' {
            self.show(kitty_id, id, command, context);
        }
        respond(command, kitty_id, Ok(()), context);
    }

    fn display_stored<L: EventListener>(
        &mut self,
        command: &Command,
        context: &mut Context<'_, L>,
    ) {
        let kitty_id = if command.id != 0 {
            command.id
        } else {
            self.numbers.get(&command.number).copied().unwrap_or(0)
        };
        match self.images.get(&kitty_id).copied() {
            Some(id) => {
                self.show(kitty_id, id, command, context);
                respond(command, kitty_id, Ok(()), context);
            }
            None => {
                let error = DecodeError::new("ENOENT", "imagen desconocida");
                respond(command, kitty_id, Err(error), context);
            }
        }
    }

    /// Muestra una imagen: en el cursor o, con `U=1`, como colocación virtual.
    fn show<L: EventListener>(
        &mut self,
        kitty_id: u32,
        id: ImageId,
        command: &Command,
        context: &mut Context<'_, L>,
    ) {
        if !command.virtual_placement {
            display(id, command, context);
            return;
        }
        // Sin id no hay placeholder que la referencie.
        if kitty_id == 0 {
            return;
        }
        let Some((width, height)) = context.store.size(id) else {
            return;
        };
        let cell = context.cell;
        let (width, height) = virtual_size(command, width, height, cell);
        let cols = if command.columns == 0 {
            placement::cells_for(width, cell.width)
        } else {
            command.columns as usize
        };
        let rows = if command.rows == 0 {
            placement::cells_for(height, cell.height)
        } else {
            command.rows as usize
        };
        self.virtuals.insert(
            kitty_id,
            VirtualPlacement {
                image: id,
                cols,
                rows,
                width,
                height,
            },
        );
        context.store.placed(id, alt_screen(context.term));
        if let Some(pixels) = context.store.announce(id) {
            context
                .outcome
                .events
                .push(TerminalEvent::ImageAdded(Arc::new(pixels)));
        }
        // Los placeholders pueden estar ya escritos en filas sin daño.
        context.outcome.damaged = true;
    }

    /// Id kitty de una transmisión; asigna uno si solo trae número.
    fn kitty_id(&mut self, command: &Command) -> u32 {
        if command.id != 0 {
            return command.id;
        }
        if command.number == 0 {
            return 0;
        }
        if self.next_auto_id < AUTO_ID_START {
            self.next_auto_id = AUTO_ID_START;
        }
        while self.images.contains_key(&self.next_auto_id) {
            self.next_auto_id = self.next_auto_id.wrapping_add(1).max(AUTO_ID_START);
        }
        let id = self.next_auto_id;
        self.next_auto_id = self.next_auto_id.wrapping_add(1).max(AUTO_ID_START);
        self.numbers.insert(command.number, id);
        id
    }

    fn delete<L: EventListener>(&mut self, command: &Command, context: &mut Context<'_, L>) {
        let free = command.delete.is_ascii_uppercase();
        let screen = placement::screen_lines(context.term);
        let everywhere = placement::all_lines(context.term);
        let cursor = context.term.grid().cursor.point;
        // Celda 1-based de `x`/`y` a 0-based.
        let x = command.source_x.saturating_sub(1) as usize;
        let y = command.source_y.saturating_sub(1) as i32;

        let changed = match command.delete.to_ascii_lowercase() {
            b'a' => {
                if free {
                    self.images.clear();
                }
                let had_virtuals = !self.virtuals.is_empty();
                self.virtuals.clear();
                placement::clear_cells(context.term, screen, |_, _| true) | had_virtuals
            }
            b'i' | b'n' => {
                let kitty_id = if command.delete.eq_ignore_ascii_case(&b'i') {
                    command.id
                } else {
                    self.numbers.get(&command.number).copied().unwrap_or(0)
                };
                let had_virtual = self.virtuals.remove(&kitty_id).is_some();
                let Some(id) = self.images.get(&kitty_id).copied() else {
                    if had_virtual {
                        context.outcome.damaged = true;
                    }
                    return;
                };
                if free {
                    self.images.remove(&kitty_id);
                }
                placement::clear_cells(context.term, everywhere, |other, _| other == id)
                    | had_virtual
            }
            b'c' => self.delete_at(context, cursor.line.0, Some(cursor.column.0)),
            b'p' => self.delete_at(context, y, Some(x)),
            b'x' => {
                let ids = ids_where(context.term, screen.clone(), |column| column == x);
                placement::clear_cells(context.term, everywhere, |id, _| ids.contains(&id))
            }
            b'y' => self.delete_at(context, y, None),
            _ => false,
        };
        if changed {
            context.outcome.damaged = true;
        }
    }

    /// Borra las imágenes que tocan la fila `line` (y la columna, si se da).
    fn delete_at<L: EventListener>(
        &mut self,
        context: &mut Context<'_, L>,
        line: i32,
        column: Option<usize>,
    ) -> bool {
        let ids = ids_where(context.term, line..line + 1, |other| {
            column.is_none_or(|column| column == other)
        });
        let everywhere = placement::all_lines(context.term);
        placement::clear_cells(context.term, everywhere, |id, _| ids.contains(&id))
    }
}

/// Ids de imagen en las celdas visibles de `lines` cuya columna cumple
/// `matches`.
fn ids_where<L: EventListener>(
    term: &Term<L>,
    lines: std::ops::Range<i32>,
    matches: impl FnMut(usize) -> bool,
) -> HashSet<ImageId> {
    let screen = placement::screen_lines(term);
    let start = lines.start.max(screen.start);
    let end = lines.end.min(screen.end);
    placement::find_images(term, start..end.max(start), matches)
}

/// Coloca una imagen del almacén según `c`/`r` del comando.
fn display<L: EventListener>(id: ImageId, command: &Command, context: &mut Context<'_, L>) {
    let Some((width, height)) = context.store.size(id) else {
        return;
    };
    let cell = context.cell;
    let (columns, rows) = (command.columns, command.rows);
    let scale = |value: u32, numerator: u32, denominator: u32| -> u32 {
        (u64::from(value) * u64::from(numerator) / u64::from(denominator.max(1))).max(1) as u32
    };
    let (shown_width, shown_height) = match (columns, rows) {
        (0, 0) => (width, height),
        (columns, 0) => {
            let shown = columns.saturating_mul(cell.width);
            (shown, scale(shown, height, width))
        }
        (0, rows) => {
            let shown = rows.saturating_mul(cell.height);
            (scale(shown, width, height), shown)
        }
        (columns, rows) => (
            columns.saturating_mul(cell.width),
            rows.saturating_mul(cell.height),
        ),
    };
    let cursor = if command.keep_cursor {
        CursorAfter::Stay
    } else {
        CursorAfter::KittyEnd
    };
    let placement = Placement::sized(id, shown_width, shown_height, cell, cursor);
    placement::place(context.term, &placement);
    context.store.placed(id, alt_screen(context.term));
    if let Some(pixels) = context.store.announce(id) {
        context
            .outcome
            .events
            .push(TerminalEvent::ImageAdded(Arc::new(pixels)));
    }
    context.outcome.damaged = true;
}

/// Tamaño mostrado de una colocación virtual: la imagen ajustada a su
/// recuadro de `c`×`r` celdas sin deformarla.
fn virtual_size(command: &Command, width: u32, height: u32, cell: CellPixels) -> (u32, u32) {
    let (width, height) = (width.max(1), height.max(1));
    let box_width = u64::from(command.columns) * u64::from(cell.width);
    let box_height = u64::from(command.rows) * u64::from(cell.height);
    let (width64, height64) = (u64::from(width), u64::from(height));
    let fitted = match (box_width, box_height) {
        (0, 0) => return (width, height),
        (box_width, 0) => (box_width, box_width * height64 / width64),
        (0, box_height) => (box_height * width64 / height64, box_height),
        (box_width, box_height) => {
            // Manda el lado que más se reduce.
            if box_width * height64 <= box_height * width64 {
                (box_width, box_width * height64 / width64)
            } else {
                (box_height * width64 / height64, box_height)
            }
        }
    };
    let clamp = |value: u64| value.clamp(1, u64::from(u32::MAX)) as u32;
    (clamp(fitted.0), clamp(fitted.1))
}

/// Decodifica la carga según medio, compresión y formato.
fn load(command: &Command, payload: &[u8]) -> Result<Decoded, DecodeError> {
    let data = match command.medium {
        b'd' => decode::base64(payload)?,
        b'f' | b't' => read_file(command, payload)?,
        _ => {
            return Err(DecodeError::new(
                "EINVAL",
                "medio de transmisión no soportado",
            ));
        }
    };
    let channels = match command.format {
        24 => 3,
        32 => 4,
        100 => 0,
        _ => return Err(DecodeError::new("EINVAL", "formato no soportado")),
    };
    let limit = if channels == 0 {
        SEQUENCE_LIMIT
    } else {
        decode::check_size(command.width, command.height)?;
        command.width as usize * command.height as usize * channels
    };
    let data = if command.compression == Some(b'z') {
        decode::inflate(&data, limit)?
    } else {
        data
    };
    if channels == 0 {
        decode::png(&data)
    } else {
        decode::raw(&data, command.width, command.height, channels)
    }
}

/// Lee la imagen de un fichero local (`t=f`) o temporal (`t=t`, se borra).
fn read_file(command: &Command, payload: &[u8]) -> Result<Vec<u8>, DecodeError> {
    let path = decode::base64(payload)?;
    let path = String::from_utf8(path)
        .map(std::path::PathBuf::from)
        .map_err(|_| DecodeError::new("EINVAL", "ruta no válida"))?;
    let metadata = std::fs::metadata(&path)
        .map_err(|error| DecodeError::new("ENOENT", format!("no se pudo abrir: {error}")))?;
    // Solo ficheros normales: un dispositivo o una tubería bloquearía el
    // hilo parser.
    if !metadata.is_file() {
        return Err(DecodeError::new("EINVAL", "no es un fichero normal"));
    }
    let mut file = std::fs::File::open(&path)
        .map_err(|error| DecodeError::new("ENOENT", format!("no se pudo abrir: {error}")))?;
    if command.offset > 0 {
        file.seek(std::io::SeekFrom::Start(command.offset as u64))
            .map_err(|error| DecodeError::new("EINVAL", error.to_string()))?;
    }
    let limit = if command.size > 0 {
        command.size.min(SEQUENCE_LIMIT)
    } else {
        SEQUENCE_LIMIT
    };
    let mut data = Vec::new();
    file.take(limit as u64)
        .read_to_end(&mut data)
        .map_err(|error| DecodeError::new("EIO", error.to_string()))?;
    if command.medium == b't' && is_protocol_temp_file(&path) {
        let _ = std::fs::remove_file(&path);
    }
    Ok(data)
}

/// kitty solo borra ficheros temporales del protocolo: dentro de la carpeta
/// temporal y con `tty-graphics-protocol` en el nombre.
fn is_protocol_temp_file(path: &std::path::Path) -> bool {
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains("tty-graphics-protocol"));
    named && path.starts_with(std::env::temp_dir())
}

/// Responde `ESC _ G i=..;OK ESC \` o el error, respetando `q`.
fn respond<L: EventListener>(
    command: &Command,
    kitty_id: u32,
    result: Result<(), DecodeError>,
    context: &mut Context<'_, L>,
) {
    if command.id == 0 && command.number == 0 {
        return;
    }
    let message = match result {
        Ok(()) if command.quiet >= 1 => return,
        Err(_) if command.quiet >= 2 => return,
        Ok(()) => "OK".to_owned(),
        Err(error) => format!("{}:{}", error.code, error.message),
    };
    let mut keys = Vec::new();
    if kitty_id != 0 {
        keys.push(format!("i={kitty_id}"));
    }
    if command.number != 0 {
        keys.push(format!("I={}", command.number));
    }
    if command.placement != 0 {
        keys.push(format!("p={}", command.placement));
    }
    let reply = format!("\x1b_G{};{message}\x1b\\", keys.join(","));
    context.outcome.replies.push(reply.into_bytes());
}
