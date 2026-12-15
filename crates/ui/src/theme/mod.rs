//! Tema de Axfterm: tokens de UI y paleta de terminal desde un mismo TOML.
//!
//! - `document`: esquema TOML y validación con línea de cada error.
//! - `tokens`: [`UiTokens`] y la derivación de hover/pulsado/texto legible.
//! - `palette`: [`TerminalPalette`] (ANSI 16 + cubo 256) para el terminal.
//! - `resolved`: [`Theme`] resuelto, variantes y tema de emergencia.
//! - `catalog`: temas de usuario en disco y búsqueda por nombre/familia.
//! - `builtin`: temas embebidos.
//! - `state`: estado global (`ThemeState`) y su API para componentes.
//! - `kit`: proyección del tema sobre gpui-kit.
//!
//! Este módulo es el único lugar del workspace con colores literales.

pub mod builtin;
pub mod catalog;
pub mod color;
pub mod document;
pub mod palette;
pub mod resolved;
pub mod state;
pub mod tokens;

mod kit;

pub use catalog::{MAX_THEME_BYTES, ThemeCatalog, load_dir, load_file};
pub use color::{ColorError, Rgb, contrast_ratio, hsla_hex};
pub use document::{ThemeDocument, ThemeError, ThemeUiDocument, parse_str};
pub use kit::apply_gpui;
pub use palette::TerminalPalette;
pub use resolved::{Theme, ThemeMeta, ThemeVariant};
pub use state::{
    ThemeState, graph_lane, graph_lane_color, install, metrics, set_theme, state, terminal_palette,
    tokens, update,
};
pub use tokens::UiTokens;
