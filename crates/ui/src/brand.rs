//! Colores de marca de terceros.
//!
//! Es la única excepción a la regla de "ningún color literal fuera del tema":
//! estos colores identifican a un producto externo y no forman parte de la
//! identidad visual de Axfterm. Las marcas monocromas (o casi negras, que
//! desaparecerían en un tema oscuro) se tintan con el token de texto.
//!
//! Los colores salen de `simple-icons` (CC0) y se indexan por el id estable
//! del icono (`brand/claude`), en una tabla y no en `match` dispersos.

use crate::gpui::{Hsla, rgb};
use crate::icons;

/// Una marca con su color oficial.
#[derive(Clone, Copy, Debug)]
pub struct BrandColor {
    /// Id del icono de la marca (`brand/claude`).
    pub id: &'static str,
    /// Nombre legible de la marca.
    pub name: &'static str,
    /// Color oficial en formato `0xRRGGBB`.
    pub rgb: u32,
    /// Si la marca es monocroma y debe tintarse con el tema.
    pub monochrome: bool,
}

const fn brand(id: &'static str, name: &'static str, rgb: u32) -> BrandColor {
    BrandColor {
        id,
        name,
        rgb,
        monochrome: false,
    }
}

const fn mono(id: &'static str, name: &'static str) -> BrandColor {
    BrandColor {
        id,
        name,
        rgb: 0x000000,
        monochrome: true,
    }
}

/// Rust.
pub const RUST: BrandColor = brand("brand/rust", "Rust", 0xF74C00);
/// OpenCode (monocroma).
pub const OPENCODE: BrandColor = mono("brand/opencode", "OpenCode");
/// GitHub Copilot (monocroma).
pub const GITHUB_COPILOT: BrandColor = mono("brand/copilot", "GitHub Copilot");
/// Claude.
pub const CLAUDE: BrandColor = brand("brand/claude", "Claude", 0xD97757);

/// Todas las marcas conocidas.
pub const BRANDS: &[BrandColor] = &[
    RUST,
    OPENCODE,
    GITHUB_COPILOT,
    CLAUDE,
    mono("brand/anthropic", "Anthropic"),
    brand("brand/gemini", "Google Gemini", 0x8E75B2),
    mono("brand/openai", "OpenAI"),
    mono("brand/antigravity", "Google Antigravity"),
    mono("brand/powershell", "PowerShell"),
    brand("brand/git", "Git", 0xF03C2E),
    brand("brand/ubuntu", "Ubuntu", 0xE95420),
    brand("brand/debian", "Debian", 0xA81D33),
    mono("brand/linux", "Linux"),
    brand("brand/fish", "fish shell", 0x34C534),
    brand("brand/bash", "GNU Bash", 0x4EAA25),
    brand("brand/nushell", "Nushell", 0x4E9A06),
    brand("brand/zsh", "Zsh", 0xF15A24),
];

/// Marca de un id de icono (`brand/gemini`).
pub fn by_id(id: &str) -> Option<BrandColor> {
    BRANDS.iter().copied().find(|brand| brand.id == id)
}

/// Marca de una ruta de icono (la que reciben los componentes).
pub fn for_path(path: &str) -> Option<BrandColor> {
    icons::id_of(path).and_then(by_id)
}

/// Devuelve el color de la marca listo para `svg().text_color(...)`.
pub fn hsla(brand: BrandColor) -> Hsla {
    rgb(brand.rgb).into()
}

/// Color de marca o el token de texto si la marca es monocroma.
pub fn tint(brand: BrandColor, text: Hsla) -> Hsla {
    if brand.monochrome { text } else { hsla(brand) }
}

/// Color con el que pintar un icono: el de su marca o `fallback` (token).
pub fn icon_color(path: &str, fallback: Hsla) -> Hsla {
    for_path(path).map_or(fallback, |brand| tint(brand, fallback))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brands_have_opaque_rgb() {
        assert!(!RUST.name.is_empty());
        assert_eq!(hsla(RUST).a, 1.0);
        assert!(!OPENCODE.name.is_empty());
    }

    #[test]
    fn monochrome_brands_use_the_text_token() {
        let text = rgb(0xabb2bf).into();
        assert_eq!(tint(OPENCODE, text), text);
        assert_eq!(tint(GITHUB_COPILOT, text), text);
        assert_ne!(tint(RUST, text), text);
    }

    #[test]
    fn every_brand_has_a_registered_icon() {
        for brand in BRANDS {
            assert!(icons::by_id(brand.id).is_some(), "sin icono: {}", brand.id);
        }
    }

    #[test]
    fn icon_color_resolves_by_path() {
        let text = rgb(0xabb2bf).into();
        assert_eq!(icon_color(icons::BRAND_CLAUDE, text), hsla(CLAUDE));
        assert_eq!(icon_color(icons::BRAND_OPENAI, text), text);
        assert_eq!(icon_color(icons::TERMINAL, text), text);
    }
}
