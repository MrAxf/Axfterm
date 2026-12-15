//! Estado global del sistema visual: tema activo, métricas y fuentes.
//!
//! Un único `Global` de GPUI ([`ThemeState`]) es la fuente de verdad. Los
//! componentes lo leen en `render` con [`state`], [`tokens`], [`metrics`] o
//! [`terminal_palette`]; la app lo cambia con [`install`], [`set_theme`] o
//! [`update`], que reproyectan gpui-kit y repintan todas las ventanas.

use std::sync::OnceLock;

use crate::fonts::FontSet;
use crate::gpui::{App, Global, Hsla, Pixels, px};
use crate::metrics::UiMetrics;

use super::builtin;
use super::kit::apply_gpui;
use super::palette::TerminalPalette;
use super::resolved::Theme;
use super::tokens::UiTokens;

/// Tamaño base de la UI por defecto, en píxeles lógicos.
pub const DEFAULT_UI_FONT_PX: f32 = 14.0;
/// Tamaño de la fuente del terminal por defecto, en píxeles lógicos.
pub const DEFAULT_MONO_FONT_PX: f32 = 13.0;

/// Todo lo que necesita un componente para pintarse con el tema activo.
#[derive(Clone, Debug)]
pub struct ThemeState {
    /// Tema resuelto (UI + terminal).
    pub theme: Theme,
    /// Métricas derivadas del tamaño base y la escala.
    pub metrics: UiMetrics,
    /// Fuentes resueltas.
    pub fonts: FontSet,
    /// Tamaño base de la UI en píxeles lógicos (ya escalado).
    pub ui_font_size: Pixels,
    /// Tamaño de la fuente del terminal.
    pub mono_font_size: Pixels,
    /// Altura de línea explícita del terminal; `0` usa la natural.
    pub terminal_line_height: Pixels,
}

impl Global for ThemeState {}

impl ThemeState {
    /// Estado inicial con el tema One Dark y fuentes del sistema.
    pub fn initial() -> Self {
        Self::new(builtin::builtin("One Dark").unwrap_or_else(Theme::fallback))
    }

    /// Estado con un tema dado y tamaños por defecto.
    pub fn new(theme: Theme) -> Self {
        let metrics = UiMetrics::scaled(DEFAULT_UI_FONT_PX, 1.0, 1.0);
        Self {
            theme,
            metrics,
            fonts: FontSet::system(),
            ui_font_size: metrics.font_size,
            mono_font_size: px(DEFAULT_MONO_FONT_PX),
            terminal_line_height: px(0.0),
        }
    }

    /// Estado de emergencia si la app no instaló uno (tests, diagnósticos).
    pub fn fallback() -> Self {
        Self::initial()
    }

    /// Mismo estado con otro tema.
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Recalcula métricas y tamaño de UI para un tamaño base y una escala.
    pub fn with_ui_font(mut self, base_font_px: f32, scale: f32) -> Self {
        self.metrics = UiMetrics::scaled(base_font_px, scale, self.metrics.display_scale);
        self.ui_font_size = self.metrics.font_size;
        self
    }

    /// Recalcula las métricas al cambiar el monitor o su escala.
    pub fn with_display_scale(&self, display_scale: f32) -> Self {
        let mut next = self.clone();
        next.metrics = next.metrics.with_display_scale(display_scale);
        next
    }

    /// Tokens de UI del tema activo.
    pub fn tokens(&self) -> UiTokens {
        self.theme.ui
    }

    /// Paleta del terminal del tema activo.
    pub fn terminal_palette(&self) -> TerminalPalette {
        self.theme.terminal
    }
}

/// Estado activo o un fallback estático.
pub fn state(cx: &App) -> &ThemeState {
    static FALLBACK: OnceLock<ThemeState> = OnceLock::new();
    cx.try_global::<ThemeState>()
        .unwrap_or_else(|| FALLBACK.get_or_init(ThemeState::fallback))
}

/// Métricas activas.
pub fn metrics(cx: &App) -> UiMetrics {
    state(cx).metrics
}

/// Tokens de UI activos.
pub fn tokens(cx: &App) -> UiTokens {
    state(cx).theme.ui
}

/// Paleta del terminal activa.
pub fn terminal_palette(cx: &App) -> TerminalPalette {
    state(cx).theme.terminal
}

/// ANSI del terminal que siguen al acento en los carriles del grafo de git:
/// azul, magenta, amarillo, cian, verde y rojo brillantes.
const GRAPH_LANES: [u8; 6] = [12, 13, 11, 14, 10, 9];

/// Color del carril `index` del grafo de git: el acento y después los ANSI
/// brillantes del tema, en ciclo.
pub fn graph_lane_color(ui: &UiTokens, terminal: &TerminalPalette, index: u16) -> Hsla {
    let cycle = GRAPH_LANES.len() + 1;
    match usize::from(index) % cycle {
        0 => ui.accent,
        n => terminal.ansi(GRAPH_LANES[n - 1]),
    }
}

/// Color del carril `index` del grafo de git con el tema activo.
pub fn graph_lane(cx: &App, index: u16) -> Hsla {
    let state = state(cx);
    graph_lane_color(&state.theme.ui, &state.theme.terminal, index)
}

/// Instala un estado, lo proyecta a gpui-kit y repinta las ventanas.
pub fn install(cx: &mut App, state: ThemeState) {
    apply_gpui(cx, &state);
    cx.set_global::<ThemeState>(state);
    cx.refresh_windows();
}

/// Cambia el tema activo en caliente conservando métricas y fuentes.
pub fn set_theme(cx: &mut App, theme: Theme) {
    let next = state(cx).clone().with_theme(theme);
    install(cx, next);
}

/// Modifica el estado activo (fuentes, tamaños, tema) y lo reinstala.
pub fn update(cx: &mut App, change: impl FnOnce(&mut ThemeState)) {
    let mut next = state(cx).clone();
    change(&mut next);
    install(cx, next);
}

/// Inicializa el sistema visual si nadie lo hizo todavía.
pub fn init(cx: &mut App) {
    if !cx.has_global::<ThemeState>() {
        install(cx, ThemeState::initial());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeVariant;

    #[test]
    fn initial_state_uses_a_resolved_builtin() {
        let state = ThemeState::initial();
        assert_eq!(state.theme.variant(), ThemeVariant::Dark);
        assert_eq!(state.theme.name(), "One Dark");
        assert!(state.ui_font_size > px(0.0));
        assert!(state.mono_font_size > px(0.0));
        assert_eq!(state.ui_font_size, state.metrics.font_size);
    }

    #[test]
    fn graph_lanes_start_with_the_accent_and_cycle() {
        let state = ThemeState::initial();
        let (ui, terminal) = (&state.theme.ui, &state.theme.terminal);
        assert_eq!(graph_lane_color(ui, terminal, 0), ui.accent);
        assert_eq!(graph_lane_color(ui, terminal, 1), terminal.ansi(12));
        let cycle = u16::try_from(GRAPH_LANES.len() + 1).unwrap_or(7);
        assert_eq!(graph_lane_color(ui, terminal, cycle), ui.accent);
    }

    #[test]
    fn display_scale_updates_metrics_only() {
        let state = ThemeState::initial();
        let hi = state.with_display_scale(2.0);
        assert_eq!(hi.metrics.display_scale, 2.0);
        assert_eq!(hi.theme.meta, state.theme.meta);
    }

    #[test]
    fn ui_font_keeps_display_scale_and_syncs_size() {
        let state = ThemeState::initial()
            .with_display_scale(1.5)
            .with_ui_font(16.0, 1.25);
        assert_eq!(state.metrics.display_scale, 1.5);
        assert_eq!(state.ui_font_size, px(20.0));
    }

    #[test]
    fn terminal_palette_comes_from_the_theme_toml() {
        let light = builtin::builtin("One Light").expect("built-in");
        let state = ThemeState::initial().with_theme(light.clone());
        assert_eq!(state.terminal_palette(), light.terminal);
        assert_ne!(
            state.terminal_palette(),
            ThemeState::initial().terminal_palette()
        );
    }
}
