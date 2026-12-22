//! Opciones de arranque y estilo visual de una terminal.

use crate::links::{LinkContext, LinkSettings};
use axf_core::{CursorShape, GraphicsConfig, TerminalSnapshot};
use axf_ui::gpui::{FontFeatures, Hsla, Pixels, SharedString};
use axf_ui::theme::TerminalPalette;
use std::time::Duration;

/// Estilo visual de una terminal: fuente, paleta y marco.
///
/// La app lo construye desde el tema y la config activos; cambiarlo con
/// `TerminalView::update_style` recalcula métricas sin recrear el PTY.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalStyle {
    /// Familia monoespaciada.
    pub font_family: SharedString,
    /// Cadena de fallback (Nerd Font, emoji, CJK).
    pub fallbacks: Vec<SharedString>,
    /// Tamaño de fuente.
    pub font_size: Pixels,
    /// Features OpenType de la fuente ([`terminal_font_features`]).
    pub font_features: FontFeatures,
    /// Altura de línea explícita; `None` usa la natural del glifo.
    pub line_height: Option<Pixels>,
    /// Paleta ANSI y colores base (`axf_ui::theme::terminal_palette(cx)`).
    pub palette: TerminalPalette,
    /// Fondo del área de terminal.
    pub background: Hsla,
    /// Borde del área de terminal; `None` lo oculta.
    pub border: Option<Hsla>,
    /// Padding interior derivado del tamaño de fuente.
    pub padding: Pixels,
    /// Radio de las esquinas inferiores (la vista vive al pie de una tarjeta
    /// redondeada); debe ser menor que `padding`.
    pub radius: Pixels,
    /// Forma del cursor mientras ningún programa pida otra (`DECSCUSR`).
    pub cursor_shape: CursorShape,
    /// Medio periodo del parpadeo del cursor; `None` lo desactiva.
    pub cursor_blink: Option<Duration>,
    /// Ancho de la scrollbar overlay en reposo y con el ratón encima.
    pub scrollbar_width: (Pixels, Pixels),
    /// Velos de búsqueda: coincidencias y coincidencia enfocada.
    pub search: SearchColors,
}

/// Colores de la búsqueda en la terminal (`search_match*` del tema).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SearchColors {
    /// Velo de cada coincidencia.
    pub matched: Hsla,
    /// Velo y contorno de la enfocada.
    pub active: Hsla,
}

/// Etiquetas de las ligaduras. DirectWrite las activa todas salvo que se
/// pongan a 0 de forma explícita.
const LIGATURE_TAGS: [&str; 3] = ["liga", "clig", "calt"];

/// Features OpenType de la terminal: ligaduras y features extra del usuario.
///
/// Con `ligatures` no se fija nada (la fuente decide). Sin ellas se apagan
/// `liga`, `clig` y `calt`. Las de `extra` van después y mandan si repiten
/// etiqueta.
pub fn terminal_font_features(ligatures: bool, extra: &[(String, u32)]) -> FontFeatures {
    let mut features: Vec<(String, u32)> = Vec::new();
    if !ligatures {
        features.extend(LIGATURE_TAGS.iter().map(|tag| ((*tag).to_owned(), 0)));
    }
    for (tag, value) in extra {
        match features.iter_mut().find(|(existing, _)| existing == tag) {
            Some(entry) => entry.1 = *value,
            None => features.push((tag.clone(), *value)),
        }
    }
    FontFeatures(std::sync::Arc::new(features))
}

/// Si la fuente puede formar ligaduras con estas features: alguna de
/// `liga`, `clig` o `calt` sigue activa.
pub(crate) fn ligatures_enabled(features: &FontFeatures) -> bool {
    LIGATURE_TAGS.iter().any(|tag| {
        !features
            .tag_value_list()
            .iter()
            .any(|(existing, value)| existing == tag && *value == 0)
    })
}

/// Opciones de arranque de una terminal.
#[derive(Clone, Debug, Default)]
pub struct TerminalOptions {
    /// Historial previo que se reproduce antes de leer el PTY.
    pub restore: Option<TerminalSnapshot>,
    /// Líneas de scrollback pedidas por la configuración.
    pub scrollback: usize,
    /// Llevar el foco de teclado a la terminal al crearla.
    pub focus: bool,
    /// Imágenes en línea (Sixel y kitty graphics).
    pub graphics: GraphicsConfig,
    /// Comportamiento de URLs y rutas clicables.
    pub links: LinkSettings,
    /// Raíz y distro contra las que se resuelven las rutas relativas.
    pub link_context: LinkContext,
    /// Botón del aviso de fin de proceso (`Reconectar` en pestañas SSH);
    /// pulsarlo emite [`crate::TerminalViewEvent::RestartRequested`].
    pub restart_label: Option<&'static str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(etiqueta, valor)` en las tablas de casos.
    type Tags = &'static [(&'static str, u32)];

    fn features(ligatures: bool, extra: &[(&str, u32)]) -> Vec<(String, u32)> {
        let extra: Vec<_> = extra
            .iter()
            .map(|(tag, value)| ((*tag).to_owned(), *value))
            .collect();
        terminal_font_features(ligatures, &extra)
            .tag_value_list()
            .to_vec()
    }

    #[test]
    fn ligature_switch_maps_to_features() {
        let owned = |list: &[(&str, u32)]| -> Vec<(String, u32)> {
            list.iter().map(|(t, v)| ((*t).to_owned(), *v)).collect()
        };
        let cases: &[(bool, Tags, Tags, bool)] = &[
            (true, &[], &[], true),
            (false, &[], &[("liga", 0), ("clig", 0), ("calt", 0)], false),
            (true, &[("ss01", 1)], &[("ss01", 1)], true),
            (true, &[("calt", 0)], &[("calt", 0)], true),
            (
                false,
                &[("calt", 1), ("zero", 1)],
                &[("liga", 0), ("clig", 0), ("calt", 1), ("zero", 1)],
                true,
            ),
        ];
        for (ligatures, extra, expected, enabled) in cases {
            let list = features(*ligatures, extra);
            assert_eq!(list, owned(expected), "{ligatures} {extra:?}");
            let built = FontFeatures(std::sync::Arc::new(list));
            assert_eq!(ligatures_enabled(&built), *enabled, "{ligatures} {extra:?}");
        }
    }
}
