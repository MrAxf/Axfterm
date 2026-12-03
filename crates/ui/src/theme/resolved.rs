//! Tema resuelto: metadatos, tokens de UI y paleta del terminal.

use serde::{Deserialize, Serialize};

use super::color::Rgb;
use super::document::{ThemeDocument, ThemeError};
use super::palette::TerminalPalette;
use super::tokens::{UiSource, UiTokens};

/// Variante clara u oscura de un tema.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeVariant {
    /// Oscura.
    #[default]
    Dark,
    /// Clara.
    Light,
}

impl ThemeVariant {
    /// Etiqueta para la UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Oscuro",
            Self::Light => "Claro",
        }
    }

    /// ¿Es oscura?
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    /// Variante opuesta.
    pub fn opposite(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Metadatos de un tema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeMeta {
    /// Nombre visible y clave de selección.
    pub name: String,
    /// Autor opcional.
    pub author: Option<String>,
    /// Familia para emparejar variantes (`One Dark`/`One Light`).
    pub family: String,
    /// Variante.
    pub variant: ThemeVariant,
}

/// Tema listo para pintar: UI y terminal comparten la misma fuente.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Metadatos.
    pub meta: ThemeMeta,
    /// Tokens de UI.
    pub ui: UiTokens,
    /// Paleta del terminal (sección `[terminal]` del TOML).
    pub terminal: TerminalPalette,
}

/// Paleta ANSI del tema de emergencia (base One Dark).
const FALLBACK_ANSI: [u32; 16] = [
    0x1e2127, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf, 0x5c6370,
    0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
];

impl Theme {
    /// Nombre visible.
    pub fn name(&self) -> &str {
        &self.meta.name
    }

    /// Variante.
    pub fn variant(&self) -> ThemeVariant {
        self.meta.variant
    }

    /// Documento TOML equivalente, listo para exportar.
    pub fn to_toml(&self) -> Result<String, ThemeError> {
        let document = ThemeDocument::from_theme(self);
        let body = toml::to_string_pretty(&document).map_err(|error| ThemeError::Serialize {
            message: error.to_string(),
        })?;
        Ok(format!(
            "# Tema de Axfterm exportado desde la aplicación.\n# Editable a mano; se recarga en caliente.\n\n{body}"
        ))
    }

    /// Tema neutro de emergencia si un built-in no parsea.
    pub fn fallback() -> Self {
        let background = Rgb::from_u32(0x1e2127);
        let text = Rgb::from_u32(0xabb2bf);
        let accent = Rgb::from_u32(0x61afef);
        let muted = Rgb::from_u32(0x8d95a3);
        let mut source = UiSource::required(
            background,
            Rgb::from_u32(0x21242b),
            Rgb::from_u32(0x3a3f4b),
            text,
            muted,
            accent,
            Rgb::from_u32(0xe06c75),
            Rgb::from_u32(0xe5c07b),
            Rgb::from_u32(0x98c379),
        );
        source.border_strong = Some(Rgb::from_u32(0x4b5260));
        source.subtle = Some(Rgb::from_u32(0x6b7280));
        source.info = Some(Rgb::from_u32(0x56b6c2));
        Self {
            meta: ThemeMeta {
                name: "One Dark".into(),
                author: None,
                family: "One".into(),
                variant: ThemeVariant::Dark,
            },
            ui: UiTokens::derive(&source),
            terminal: TerminalPalette::new(
                text.to_hsla(),
                background.to_hsla(),
                accent.to_hsla(),
                Rgb::rgba(accent.r, accent.g, accent.b, 0x60).to_hsla(),
                Rgb::from_u32(0x6b7280).to_hsla(),
                FALLBACK_ANSI.map(|hex| Rgb::from_u32(hex).to_hsla()),
            ),
        }
    }
}
