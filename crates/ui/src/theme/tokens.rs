//! Tokens de UI y su derivación.
//!
//! Un tema declara unos pocos colores obligatorios; el resto (hover, pulsado,
//! texto legible sobre cada tono, selección) se deriva aquí para que todos los
//! temas, built-in o de usuario, produzcan el mismo juego completo de tokens.

use super::color::Rgb;
use crate::gpui::Hsla;

/// Juego completo de colores de la UI, ya resueltos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiTokens {
    /// Fondo de la ventana.
    pub background: Hsla,
    /// Superficie de sidebar, barras y filas.
    pub surface: Hsla,
    /// Superficie elevada (popovers, tarjetas).
    pub surface_raised: Hsla,
    /// Superficie de hover para filas, botones y menús.
    pub surface_hover: Hsla,
    /// Superficie pulsada o seleccionada.
    pub surface_active: Hsla,
    /// Acento de hover para acciones primarias.
    pub accent_hover: Hsla,
    /// Acento pulsado para acciones primarias.
    pub accent_active: Hsla,
    /// Pista del switch apagado.
    pub switch_off: Hsla,
    /// Borde normal.
    pub border: Hsla,
    /// Borde de énfasis (separadores, scrollbar).
    pub border_strong: Hsla,
    /// Texto principal.
    pub text: Hsla,
    /// Texto secundario.
    pub muted: Hsla,
    /// Texto sutil (metadatos).
    pub subtle: Hsla,
    /// Color de acento.
    pub accent: Hsla,
    /// Texto legible sobre el acento.
    pub accent_text: Hsla,
    /// Error.
    pub danger: Hsla,
    /// Texto sobre error.
    pub danger_text: Hsla,
    /// Advertencia.
    pub warning: Hsla,
    /// Texto sobre advertencia.
    pub warning_text: Hsla,
    /// Éxito.
    pub success: Hsla,
    /// Texto sobre éxito.
    pub success_text: Hsla,
    /// Información.
    pub info: Hsla,
    /// Texto sobre información.
    pub info_text: Hsla,
    /// Fondo de selección.
    pub selection: Hsla,
    /// Anillo de foco.
    pub focus: Hsla,
    /// Velo de modal.
    pub overlay: Hsla,
    /// Capa base del chrome (barra de título, sidebar, barra de estado y el
    /// canal entre paneles): un escalón por debajo del lienzo de la terminal.
    pub chrome: Hsla,
    /// Hover de filas y botones sobre el chrome.
    pub chrome_hover: Hsla,
    /// Pulsado sobre el chrome.
    pub chrome_active: Hsla,
    /// Separador discreto sobre el chrome.
    pub chrome_border: Hsla,
    /// Superficie de los laterales (sidebar y panel derecho): un escalón
    /// entre el chrome y el lienzo, para que se distingan del resto.
    pub sidebar: Hsla,
    /// Hover sobre los laterales.
    pub sidebar_hover: Hsla,
    /// Pulsado sobre los laterales.
    pub sidebar_active: Hsla,
    /// Acento translúcido para filas y pestañas seleccionadas.
    pub accent_soft: Hsla,
    /// Acento a media alfa: anillos sin foco y barras de selección.
    pub accent_muted: Hsla,
    /// Color de sombra de tarjetas y overlays.
    pub shadow: Hsla,
    /// Halo de acento alrededor del panel enfocado.
    pub glow: Hsla,
    /// Separador translúcido sobre el lienzo (tiras de pestañas, barras).
    pub divider: Hsla,
    /// Hover de controles fantasma (sin fondo propio) sobre cualquier capa.
    pub ghost_hover: Hsla,
    /// Pulsado de controles fantasma.
    pub ghost_active: Hsla,
    /// Advertencia translúcida: pestañas y filas que piden atención.
    pub warning_soft: Hsla,
    /// Error translúcido: barras de confirmación destructiva.
    pub danger_soft: Hsla,
    /// Git: archivo añadido o sin seguimiento (de `success`).
    pub git_added: Hsla,
    /// Git: archivo modificado o renombrado (de `warning`).
    pub git_modified: Hsla,
    /// Git: archivo borrado (de `danger`).
    pub git_deleted: Hsla,
    /// Git: archivo en conflicto (`danger` hacia `warning`).
    pub git_conflict: Hsla,
    /// Búsqueda en la terminal: coincidencias (de `warning`, translúcido).
    pub search_match: Hsla,
    /// Búsqueda en la terminal: coincidencia enfocada (de `accent`).
    pub search_match_active: Hsla,
}

/// Colores de UI tal como los declara un tema: obligatorios y opcionales.
///
/// Los opcionales en `None` se derivan en [`UiTokens::derive`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct UiSource {
    pub(crate) background: Rgb,
    pub(crate) surface: Rgb,
    pub(crate) border: Rgb,
    pub(crate) text: Rgb,
    pub(crate) muted: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) danger: Rgb,
    pub(crate) warning: Rgb,
    pub(crate) success: Rgb,
    pub(crate) surface_raised: Option<Rgb>,
    pub(crate) surface_hover: Option<Rgb>,
    pub(crate) surface_active: Option<Rgb>,
    pub(crate) accent_hover: Option<Rgb>,
    pub(crate) accent_active: Option<Rgb>,
    pub(crate) switch_off: Option<Rgb>,
    pub(crate) border_strong: Option<Rgb>,
    pub(crate) subtle: Option<Rgb>,
    pub(crate) accent_text: Option<Rgb>,
    pub(crate) info: Option<Rgb>,
    pub(crate) selection: Option<Rgb>,
    pub(crate) focus: Option<Rgb>,
    pub(crate) chrome: Option<Rgb>,
    pub(crate) sidebar: Option<Rgb>,
    pub(crate) git_added: Option<Rgb>,
    pub(crate) git_modified: Option<Rgb>,
    pub(crate) git_deleted: Option<Rgb>,
    pub(crate) git_conflict: Option<Rgb>,
    pub(crate) search_match: Option<Rgb>,
    pub(crate) search_match_active: Option<Rgb>,
}

impl UiSource {
    /// Fuente con solo los colores obligatorios; el resto se deriva.
    #[expect(
        clippy::too_many_arguments,
        reason = "los nueve colores obligatorios del esquema, en orden"
    )]
    pub(crate) fn required(
        background: Rgb,
        surface: Rgb,
        border: Rgb,
        text: Rgb,
        muted: Rgb,
        accent: Rgb,
        danger: Rgb,
        warning: Rgb,
        success: Rgb,
    ) -> Self {
        Self {
            background,
            surface,
            border,
            text,
            muted,
            accent,
            danger,
            warning,
            success,
            surface_raised: None,
            surface_hover: None,
            surface_active: None,
            accent_hover: None,
            accent_active: None,
            switch_off: None,
            border_strong: None,
            subtle: None,
            accent_text: None,
            info: None,
            selection: None,
            focus: None,
            chrome: None,
            sidebar: None,
            git_added: None,
            git_modified: None,
            git_deleted: None,
            git_conflict: None,
            search_match: None,
            search_match_active: None,
        }
    }
}

/// Velo opaco al 59 % que oscurece el fondo bajo un modal.
const OVERLAY: Rgb = Rgb::rgba(0, 0, 0, 150);
/// Alfa de la selección derivada del acento.
const SELECTION_ALPHA: u8 = 96;
/// Alfa del acento suave (selección de filas y pestañas).
const ACCENT_SOFT_ALPHA: u8 = 38;
/// Alfa del acento a media intensidad.
const ACCENT_MUTED_ALPHA: u8 = 115;
/// Alfa del halo de foco.
const GLOW_ALPHA: u8 = 56;
/// Alfa del texto en separadores translúcidos.
const DIVIDER_ALPHA: u8 = 15;
/// Alfa del texto en hover y pulsado de controles fantasma.
const GHOST_HOVER_ALPHA: u8 = 18;
const GHOST_ACTIVE_ALPHA: u8 = 31;
/// Alfa de los tonos de estado suaves.
const WARNING_SOFT_ALPHA: u8 = 38;
const DANGER_SOFT_ALPHA: u8 = 20;
/// Alfa del velo de las coincidencias de búsqueda.
const SEARCH_MATCH_ALPHA: u8 = 77;
/// Alfa del velo de la coincidencia enfocada.
const SEARCH_ACTIVE_ALPHA: u8 = 140;
/// Contraste mínimo del texto sutil (WCAG AA para texto pequeño).
const SUBTLE_MIN_CONTRAST: f64 = 4.5;
/// Contraste mínimo de las decoraciones git derivadas.
const GIT_MIN_CONTRAST: f64 = 3.0;
/// Alfa de la sombra en temas oscuros y claros.
const SHADOW_ALPHA_DARK: u8 = 120;
const SHADOW_ALPHA_LIGHT: u8 = 30;
/// Laterales en temas oscuros: el lienzo aclarado hacia el texto, para que
/// se separen a la vez del chrome y de las tarjetas de terminal.
const SIDEBAR_DARK_LIFT: f32 = 0.035;
/// Laterales en temas claros: del chrome hacia el lienzo.
const SIDEBAR_LIGHT_MIX: f32 = 0.6;
/// Por debajo de esta luminancia el fondo se considera oscuro.
const DARK_LUMINANCE: f64 = 0.35;

/// Capa de chrome por defecto: en temas oscuros, el fondo oscurecido; en
/// claros, el fondo teñido hacia el texto secundario.
fn derive_chrome(background: Rgb, muted: Rgb) -> Rgb {
    if background.luminance() < DARK_LUMINANCE {
        background.darken(0.3)
    } else {
        background.mix(muted, 0.075)
    }
}

/// Superficie de los laterales por defecto: siempre más clara que el chrome.
fn derive_sidebar(background: Rgb, chrome: Rgb, text: Rgb) -> Rgb {
    if background.luminance() < DARK_LUMINANCE {
        background.mix(text, SIDEBAR_DARK_LIFT)
    } else {
        chrome.mix(background, SIDEBAR_LIGHT_MIX)
    }
}

/// Acerca `color` a `toward` en pasos pequeños hasta que contraste al menos
/// `min` con todas las `surfaces` (o hasta llegar a `toward`).
fn readable_on(color: Rgb, surfaces: &[Rgb], toward: Rgb, min: f64) -> Rgb {
    const STEPS: u8 = 20;
    for step in 0..=STEPS {
        let candidate = color.mix(toward, f32::from(step) / f32::from(STEPS));
        if surfaces
            .iter()
            .all(|surface| candidate.contrast(*surface) >= min)
        {
            return candidate;
        }
    }
    toward
}

fn with_alpha(color: Rgb, alpha: u8) -> Rgb {
    Rgb::rgba(color.r, color.g, color.b, alpha)
}

impl UiTokens {
    /// Tokens neutros para tests y para el arranque sin tema.
    pub fn placeholder() -> Self {
        let color = Hsla::default();
        Self {
            background: color,
            surface: color,
            surface_raised: color,
            surface_hover: color,
            surface_active: color,
            accent_hover: color,
            accent_active: color,
            switch_off: color,
            border: color,
            border_strong: color,
            text: color,
            muted: color,
            subtle: color,
            accent: color,
            accent_text: color,
            danger: color,
            danger_text: color,
            warning: color,
            warning_text: color,
            success: color,
            success_text: color,
            info: color,
            info_text: color,
            selection: color,
            focus: color,
            overlay: color,
            chrome: color,
            chrome_hover: color,
            chrome_active: color,
            chrome_border: color,
            sidebar: color,
            sidebar_hover: color,
            sidebar_active: color,
            accent_soft: color,
            accent_muted: color,
            shadow: color,
            glow: color,
            divider: color,
            ghost_hover: color,
            ghost_active: color,
            warning_soft: color,
            danger_soft: color,
            git_added: color,
            git_modified: color,
            git_deleted: color,
            git_conflict: color,
            search_match: color,
            search_match_active: color,
        }
    }

    /// Completa los tokens derivados a partir de lo que declara el tema.
    pub(crate) fn derive(source: &UiSource) -> Self {
        let text = source.text;
        let raised = source
            .surface_raised
            .unwrap_or_else(|| source.surface.lighten(0.06));
        let accent = source.accent;
        let info = source.info.unwrap_or(accent);
        let dark = source.background.luminance() < DARK_LUMINANCE;
        let chrome = source
            .chrome
            .unwrap_or_else(|| derive_chrome(source.background, source.muted));
        let sidebar = source
            .sidebar
            .unwrap_or_else(|| derive_sidebar(source.background, chrome, text));
        // El texto sutil se pinta sobre el fondo, el chrome y los popovers:
        // declarado o derivado, se aclara hasta ser legible en los tres.
        let subtle = readable_on(
            source
                .subtle
                .unwrap_or_else(|| source.muted.mix(source.background, 0.35)),
            &[source.background, raised, chrome, sidebar],
            text,
            SUBTLE_MIN_CONTRAST,
        );
        // Las decoraciones git tiñen nombres en los laterales y el lienzo:
        // derivadas, se acercan al texto hasta ser legibles; declaradas, se
        // respetan.
        let git = |declared: Option<Rgb>, base: Rgb| {
            declared
                .unwrap_or_else(|| {
                    readable_on(base, &[source.background, sidebar], text, GIT_MIN_CONTRAST)
                })
                .to_hsla()
        };
        let shadow_alpha = if dark {
            SHADOW_ALPHA_DARK
        } else {
            SHADOW_ALPHA_LIGHT
        };
        Self {
            background: source.background.to_hsla(),
            surface: source.surface.to_hsla(),
            surface_raised: raised.to_hsla(),
            surface_hover: source
                .surface_hover
                .unwrap_or_else(|| raised.mix(text, 0.06))
                .to_hsla(),
            surface_active: source
                .surface_active
                .unwrap_or_else(|| raised.mix(text, 0.12))
                .to_hsla(),
            accent_hover: source
                .accent_hover
                .unwrap_or_else(|| accent.mix(text, 0.10))
                .to_hsla(),
            accent_active: source
                .accent_active
                .unwrap_or_else(|| accent.mix(text, 0.18))
                .to_hsla(),
            switch_off: source
                .switch_off
                .unwrap_or_else(|| source.muted.mix(source.surface, 0.45))
                .to_hsla(),
            border: source.border.to_hsla(),
            border_strong: source
                .border_strong
                .unwrap_or_else(|| source.border.lighten(0.12))
                .to_hsla(),
            text: text.to_hsla(),
            muted: source.muted.to_hsla(),
            subtle: subtle.to_hsla(),
            accent: accent.to_hsla(),
            accent_text: source
                .accent_text
                .unwrap_or_else(|| accent.readable_text())
                .to_hsla(),
            danger: source.danger.to_hsla(),
            danger_text: source.danger.readable_text().to_hsla(),
            warning: source.warning.to_hsla(),
            warning_text: source.warning.readable_text().to_hsla(),
            success: source.success.to_hsla(),
            success_text: source.success.readable_text().to_hsla(),
            info: info.to_hsla(),
            info_text: info.readable_text().to_hsla(),
            selection: source
                .selection
                .unwrap_or(Rgb::rgba(accent.r, accent.g, accent.b, SELECTION_ALPHA))
                .to_hsla(),
            focus: source.focus.unwrap_or(accent).to_hsla(),
            overlay: OVERLAY.to_hsla(),
            chrome: chrome.to_hsla(),
            chrome_hover: chrome.mix(text, 0.07).to_hsla(),
            chrome_active: chrome.mix(text, 0.12).to_hsla(),
            chrome_border: chrome.mix(source.border, 0.6).to_hsla(),
            sidebar: sidebar.to_hsla(),
            sidebar_hover: sidebar.mix(text, 0.07).to_hsla(),
            sidebar_active: sidebar.mix(text, 0.12).to_hsla(),
            accent_soft: with_alpha(accent, ACCENT_SOFT_ALPHA).to_hsla(),
            accent_muted: with_alpha(accent, ACCENT_MUTED_ALPHA).to_hsla(),
            shadow: Rgb::rgba(0, 0, 0, shadow_alpha).to_hsla(),
            glow: with_alpha(accent, GLOW_ALPHA).to_hsla(),
            divider: with_alpha(text, DIVIDER_ALPHA).to_hsla(),
            ghost_hover: with_alpha(text, GHOST_HOVER_ALPHA).to_hsla(),
            ghost_active: with_alpha(text, GHOST_ACTIVE_ALPHA).to_hsla(),
            warning_soft: with_alpha(source.warning, WARNING_SOFT_ALPHA).to_hsla(),
            danger_soft: with_alpha(source.danger, DANGER_SOFT_ALPHA).to_hsla(),
            git_added: git(source.git_added, source.success),
            git_modified: git(source.git_modified, source.warning),
            git_deleted: git(source.git_deleted, source.danger),
            git_conflict: git(source.git_conflict, source.danger.mix(source.warning, 0.35)),
            search_match: source
                .search_match
                .unwrap_or_else(|| with_alpha(source.warning, SEARCH_MATCH_ALPHA))
                .to_hsla(),
            search_match_active: source
                .search_match_active
                .unwrap_or_else(|| with_alpha(accent, SEARCH_ACTIVE_ALPHA))
                .to_hsla(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> UiSource {
        UiSource::required(
            Rgb::from_u32(0x1e2127),
            Rgb::from_u32(0x21242b),
            Rgb::from_u32(0x3a3f4b),
            Rgb::from_u32(0xabb2bf),
            Rgb::from_u32(0x8d95a3),
            Rgb::from_u32(0x61afef),
            Rgb::from_u32(0xe06c75),
            Rgb::from_u32(0xe5c07b),
            Rgb::from_u32(0x98c379),
        )
    }

    #[test]
    fn missing_optionals_are_derived_and_distinct() {
        let tokens = UiTokens::derive(&source());
        assert_ne!(tokens.surface_raised, tokens.surface);
        assert_ne!(tokens.surface_hover, tokens.surface_raised);
        assert_ne!(tokens.surface_active, tokens.surface_hover);
        assert_ne!(tokens.accent_hover, tokens.accent);
        assert_ne!(tokens.border_strong, tokens.border);
        assert_eq!(tokens.info, tokens.accent);
        assert_eq!(tokens.focus, tokens.accent);
        assert!(tokens.selection.a < 1.0);
    }

    #[test]
    fn derived_text_tokens_pass_aa_on_their_tone() {
        let tokens = UiTokens::derive(&source());
        for (fill, text) in [
            (tokens.accent, tokens.accent_text),
            (tokens.danger, tokens.danger_text),
            (tokens.warning, tokens.warning_text),
            (tokens.success, tokens.success_text),
            (tokens.info, tokens.info_text),
        ] {
            assert!(Rgb::from(text).contrast(Rgb::from(fill)) >= 4.5);
        }
    }

    #[test]
    fn git_tokens_are_readable_and_distinct() {
        let tokens = UiTokens::derive(&source());
        let colors = [
            tokens.git_added,
            tokens.git_modified,
            tokens.git_deleted,
            tokens.git_conflict,
        ];
        for color in colors {
            for surface in [tokens.background, tokens.sidebar] {
                assert!(Rgb::from(color).contrast(Rgb::from(surface)) >= GIT_MIN_CONTRAST);
            }
        }
        assert_ne!(tokens.git_conflict, tokens.git_deleted);
        let mut declared = source();
        declared.git_added = Some(Rgb::from_u32(0x00ff00));
        assert_eq!(
            UiTokens::derive(&declared).git_added,
            Rgb::from_u32(0x00ff00).to_hsla()
        );
    }

    #[test]
    fn chrome_sits_below_the_canvas_in_both_variants() {
        let dark = UiTokens::derive(&source());
        let background = Rgb::from(dark.background);
        let chrome = Rgb::from(dark.chrome);
        assert!(chrome.luminance() < background.luminance());
        assert!(Rgb::from(dark.text).contrast(chrome) >= 4.5);
        assert!(Rgb::from(dark.text).contrast(Rgb::from(dark.chrome_active)) >= 4.5);

        let mut light = source();
        light.background = Rgb::from_u32(0xfafafa);
        light.text = Rgb::from_u32(0x383a42);
        light.muted = Rgb::from_u32(0x696c77);
        let light = UiTokens::derive(&light);
        assert!(Rgb::from(light.chrome).luminance() < Rgb::from(light.background).luminance());
        assert!(light.shadow.a < dark.shadow.a);
    }

    #[test]
    fn sidebar_is_lighter_than_chrome_and_distinct_from_canvas() {
        let check = |tokens: UiTokens| {
            let chrome = Rgb::from(tokens.chrome).luminance();
            let sidebar = Rgb::from(tokens.sidebar).luminance();
            assert!(chrome < sidebar);
            assert_ne!(tokens.sidebar, tokens.background);
            assert!(Rgb::from(tokens.text).contrast(Rgb::from(tokens.sidebar)) >= 4.5);
        };
        let dark = UiTokens::derive(&source());
        check(dark);
        assert!(
            Rgb::from(dark.sidebar).luminance() > Rgb::from(dark.background).luminance(),
            "en oscuro, los laterales quedan por encima del lienzo"
        );
        let mut light = source();
        light.background = Rgb::from_u32(0xfafafa);
        light.text = Rgb::from_u32(0x383a42);
        light.muted = Rgb::from_u32(0x696c77);
        check(UiTokens::derive(&light));
    }

    #[test]
    fn soft_tokens_are_translucent_accent() {
        let tokens = UiTokens::derive(&source());
        for token in [tokens.accent_soft, tokens.accent_muted, tokens.glow] {
            assert!(token.a > 0.0 && token.a < 1.0);
            assert!((token.h - tokens.accent.h).abs() < 0.01);
        }
        assert!(tokens.accent_soft.a < tokens.accent_muted.a);
    }

    #[test]
    fn declared_optionals_win_over_derivation() {
        let mut declared = source();
        declared.focus = Some(Rgb::from_u32(0xff0000));
        declared.info = Some(Rgb::from_u32(0x00ff00));
        let tokens = UiTokens::derive(&declared);
        assert_eq!(tokens.focus, Rgb::from_u32(0xff0000).to_hsla());
        assert_eq!(tokens.info, Rgb::from_u32(0x00ff00).to_hsla());
    }
}
