//! Explorador de archivos de Axfterm, sin GPUI.
//!
//! - [`ProjectLocation`]: raíz local o WSL, rutas nativas y listado.
//! - [`ListOptions`]: ocultos, `.gitignore` y exclusiones.
//! - [`ProjectLocation::search`]: búsqueda por nombre en todo el proyecto.
//! - [`RuleSet`]: reglas de apertura (usuario + integradas) por tipo de
//!   archivo.
//! - [`expand`]: marcadores `{path}`, `{dir}`… citados para la shell.
//!
//! Las rutas relativas usan `/` y `""` es la raíz. Todo lo que toca disco o
//! procesos bloquea y se ejecuta fuera del hilo de UI.

mod entry;
mod listing;
mod location;
mod pattern;
mod rules;
mod search;
mod template;
mod watch;
pub mod wsl;

pub use entry::{
    Entry, EntryKind, MAX_ENTRIES, depth_of, join_rel, name_of, parent_rel, sort_entries,
};
pub use listing::{ListError, ListOptions, list_local, list_wsl};
pub use location::ProjectLocation;
pub use pattern::{Pattern, PatternSet};
pub use rules::{BUILTIN, RuleSet, builtin_rules};
pub use search::{
    MAX_HITS, SearchHit, SearchResult, name_matches, normalize_query, search_local, search_wsl,
};
pub use template::{Position, expand, expand_editor};
pub use watch::{DEBOUNCE, DirChanges, DirWatcher, WatchError, watch};
