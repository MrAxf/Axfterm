//! Enlaces en la salida de la terminal: URLs y rutas clicables.
//!
//! - `url`: `http(s)://` y `file://` en texto plano y en URIs OSC 8.
//! - `path`: rutas Windows, UNC, WSL, Unix y relativas, con posición
//!   (`x.rs:42:7`, `x.rs(42,7)`, `File "x.py", line 42`).
//! - `logical_line`: une las filas partidas por ajuste de línea y traduce
//!   caracteres a celdas.
//! - `resolve`: rutas candidatas contra el cwd y la raíz del proyecto, y caché
//!   de existencia (la comprobación corre fuera del hilo de UI).
//!
//! Todo es puro salvo `resolve::check`, que toca el disco.

mod logical_line;
mod path;
mod resolve;
mod url;

#[cfg(test)]
mod tests;

pub(crate) use logical_line::{CellSpan, LogicalLine};
pub use resolve::LinkContext;
pub(crate) use resolve::{CacheKey, LinkCache, candidates, check};
pub(crate) use url::uri_kind;

/// Cómo se comportan los enlaces de una terminal (`[terminal]` y `[files]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkSettings {
    /// Detectar rutas además de URLs.
    pub paths: bool,
    /// Hace falta `Ctrl` para resaltar y abrir con el ratón.
    pub require_ctrl: bool,
    /// Hay editor configurado: los scripts se abren en él en vez de revelarse.
    pub editor: bool,
}

impl Default for LinkSettings {
    fn default() -> Self {
        Self {
            paths: true,
            require_ctrl: true,
            editor: false,
        }
    }
}

/// Ruta tal como aparece en el texto, con su posición si la lleva.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PathLink {
    pub(crate) raw: String,
    pub(crate) line: Option<u32>,
    pub(crate) column: Option<u32>,
}

/// Qué es un enlace detectado.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LinkKind {
    /// URL web (`http(s)://`), se abre en el navegador.
    Url(String),
    /// Ruta, aún sin resolver ni comprobar.
    Path(PathLink),
}

/// Enlace encontrado en un texto, con su rango en caracteres (fin exclusivo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkMatch {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: LinkKind,
}

/// Busca enlaces en `text`. Las URLs ganan a las rutas que se solapan con
/// ellas; las rutas solo se buscan si `paths` está activo.
pub(crate) fn find_links(text: &str, paths: bool) -> Vec<LinkMatch> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = url::find_urls(&chars);
    if paths {
        for candidate in path::find_paths(&chars) {
            let overlaps = found
                .iter()
                .any(|kept| candidate.start < kept.end && kept.start < candidate.end);
            if !overlaps {
                found.push(candidate);
            }
        }
    }
    if !paths {
        found.retain(|found| matches!(found.kind, LinkKind::Url(_)));
    }
    found.sort_by_key(|found| found.start);
    found
}
