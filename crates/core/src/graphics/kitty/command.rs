//! Parseo de un comando kitty graphics: `clave=valor,...;carga`.
//!
//! Las claves se resuelven con una tabla; una clave desconocida se ignora,
//! como hace kitty.

/// Comando de kitty graphics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Command {
    /// `a`: `t` transmitir, `T` transmitir y mostrar, `p` mostrar, `d` borrar,
    /// `q` consultar.
    pub(crate) action: u8,
    /// `f`: 24 (RGB), 32 (RGBA) o 100 (PNG).
    pub(crate) format: u32,
    /// `t`: `d` directo, `f` fichero, `t` fichero temporal, `s` memoria
    /// compartida.
    pub(crate) medium: u8,
    /// `o`: `z` si la carga va comprimida con zlib.
    pub(crate) compression: Option<u8>,
    /// `i`: id de imagen.
    pub(crate) id: u32,
    /// `I`: número de imagen (el terminal elige el id).
    pub(crate) number: u32,
    /// `p`: id de colocación.
    pub(crate) placement: u32,
    /// `m`: quedan más trozos.
    pub(crate) more: bool,
    /// `s`, `v`: tamaño en píxeles de datos crudos.
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// `S`, `O`: bytes a leer y desplazamiento en un fichero.
    pub(crate) size: usize,
    pub(crate) offset: usize,
    /// `x`, `y`, `w`, `h`: rectángulo de la imagen a mostrar.
    pub(crate) source_x: u32,
    pub(crate) source_y: u32,
    pub(crate) source_width: u32,
    pub(crate) source_height: u32,
    /// `c`, `r`: celdas en que se muestra (0 = automático).
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    /// `C=1`: no mover el cursor.
    pub(crate) keep_cursor: bool,
    /// `U=1`: colocación virtual, que se muestra con placeholders Unicode.
    pub(crate) virtual_placement: bool,
    /// `q`: 1 calla los OK, 2 calla también los errores.
    pub(crate) quiet: u8,
    /// `d`: qué borrar.
    pub(crate) delete: u8,
}

impl Default for Command {
    fn default() -> Self {
        Self {
            action: b't',
            format: 32,
            medium: b'd',
            compression: None,
            id: 0,
            number: 0,
            placement: 0,
            more: false,
            width: 0,
            height: 0,
            size: 0,
            offset: 0,
            source_x: 0,
            source_y: 0,
            source_width: 0,
            source_height: 0,
            columns: 0,
            rows: 0,
            keep_cursor: false,
            virtual_placement: false,
            quiet: 0,
            delete: b'a',
        }
    }
}

type Setter = fn(&mut Command, &[u8]);

/// Clave → cómo se guarda su valor.
const KEYS: &[(u8, Setter)] = &[
    (b'a', |c, v| c.action = letter(v, c.action)),
    (b'f', |c, v| c.format = number(v)),
    (b't', |c, v| c.medium = letter(v, c.medium)),
    (b'o', |c, v| c.compression = v.first().copied()),
    (b'i', |c, v| c.id = number(v)),
    (b'I', |c, v| c.number = number(v)),
    (b'p', |c, v| c.placement = number(v)),
    (b'm', |c, v| c.more = number(v) == 1),
    (b's', |c, v| c.width = number(v)),
    (b'v', |c, v| c.height = number(v)),
    (b'S', |c, v| c.size = number(v) as usize),
    (b'O', |c, v| c.offset = number(v) as usize),
    (b'x', |c, v| c.source_x = number(v)),
    (b'y', |c, v| c.source_y = number(v)),
    (b'w', |c, v| c.source_width = number(v)),
    (b'h', |c, v| c.source_height = number(v)),
    (b'c', |c, v| c.columns = number(v)),
    (b'r', |c, v| c.rows = number(v)),
    (b'C', |c, v| c.keep_cursor = number(v) == 1),
    (b'U', |c, v| c.virtual_placement = number(v) == 1),
    (b'q', |c, v| c.quiet = number(v).min(2) as u8),
    (b'd', |c, v| c.delete = letter(v, c.delete)),
];

fn letter(value: &[u8], fallback: u8) -> u8 {
    value.first().copied().unwrap_or(fallback)
}

/// Entero sin signo; lo que no lo es vale 0.
fn number(value: &[u8]) -> u32 {
    std::str::from_utf8(value)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

/// Separa claves y carga: `(comando, carga base64)`.
pub(crate) fn parse(data: &[u8]) -> (Command, &[u8]) {
    let (control, payload) = match data.iter().position(|&byte| byte == b';') {
        Some(at) => (&data[..at], &data[at + 1..]),
        None => (data, &[][..]),
    };
    let mut command = Command::default();
    for pair in control.split(|&byte| byte == b',') {
        let Some(at) = pair.iter().position(|&byte| byte == b'=') else {
            continue;
        };
        let (key, value) = (&pair[..at], &pair[at + 1..]);
        let [key] = key else {
            continue;
        };
        if let Some((_, set)) = KEYS.iter().find(|(name, _)| name == key) {
            set(&mut command, value);
        }
    }
    (command, payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claves_y_carga() {
        let (command, payload) = parse(b"a=T,f=100,i=7,q=2,c=10,m=1,C=1,U=1;QUJD");
        assert_eq!(command.action, b'T');
        assert_eq!(command.format, 100);
        assert_eq!(command.id, 7);
        assert_eq!(command.quiet, 2);
        assert_eq!(command.columns, 10);
        assert!(command.more);
        assert!(command.keep_cursor);
        assert!(command.virtual_placement);
        assert_eq!(payload, b"QUJD");
    }

    #[test]
    fn valores_por_defecto_y_claves_desconocidas() {
        let (command, payload) = parse(b"Z=9,i=abc,zz=1");
        assert_eq!(command.action, b't');
        assert_eq!(command.format, 32);
        assert_eq!(command.id, 0);
        assert!(payload.is_empty());
    }
}
