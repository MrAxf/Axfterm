//! Apariencia: de `[ui]`/`[terminal]` y el catálogo de temas al estado
//! global de `axf_ui` y al estilo de las terminales.

use axf_config::{Config, CursorStyle, TerminalConfig, parse_font_feature};
use axf_core::CursorShape;
use axf_term_view::{SearchColors, TerminalStyle, terminal_font_features};
use axf_ui::fonts;
use axf_ui::gpui::{App, px};
use axf_ui::theme::{self, Theme, ThemeCatalog, ThemeState, builtin};

/// Catálogo completo: temas embebidos + temas de usuario.
///
/// `user` se carga fuera del hilo de UI (`theme::load_dir`).
pub(crate) fn catalog(user: ThemeCatalog) -> ThemeCatalog {
    let mut catalog = builtin::load_builtins();
    catalog.extend_unique(user.themes);
    catalog.errors.extend(user.errors);
    catalog
}

/// Tema pedido por la config; si no existe se avisa y se usa One Dark.
pub(crate) fn pick_theme(catalog: &ThemeCatalog, name: &str) -> (Theme, Option<String>) {
    match catalog.find(name) {
        Some(theme) => (theme.clone(), None),
        None => (
            builtin::builtin("One Dark").unwrap_or_else(Theme::fallback),
            Some(format!("El tema «{name}» no existe; se usa One Dark.")),
        ),
    }
}

/// Aplica tema, fuentes y tamaños. Devuelve avisos para el usuario.
pub(crate) fn apply(cx: &mut App, config: &Config, catalog: &ThemeCatalog) -> Vec<String> {
    let (theme, warning) = pick_theme(catalog, &config.ui.theme);
    let installed = cx.text_system().all_font_names();
    let font_set = fonts::resolve(
        &installed,
        config.ui.font_family.as_deref(),
        config.terminal.font_family.as_deref(),
        0,
        Vec::new(),
    );
    let mut warnings: Vec<String> = warning.into_iter().collect();
    warnings.extend(font_set.warnings.iter().cloned());
    let mono = config.terminal.font_size;
    let line_height = mono * config.terminal.line_height;
    let current = theme::state(cx).metrics.display_scale;
    let mut state = ThemeState::new(theme)
        .with_ui_font(config.ui.font_size, config.ui.scale)
        .with_display_scale(current);
    state.fonts = font_set;
    state.mono_font_size = px(mono);
    state.terminal_line_height = px(line_height);
    theme::install(cx, state);
    warnings
}

/// Estilo de terminal derivado del tema activo y de `[terminal]`.
pub(crate) fn terminal_style(cx: &App, terminal: &TerminalConfig) -> TerminalStyle {
    let state = theme::state(cx);
    // La validación ya rechazó las entradas que no parsean.
    let features: Vec<_> = terminal
        .font_features
        .iter()
        .filter_map(|entry| parse_font_feature(entry))
        .collect();
    let palette = state.terminal_palette();
    let line_height = state.terminal_line_height;
    TerminalStyle {
        font_family: state.fonts.mono.clone(),
        fallbacks: state.fonts.mono_fallbacks.clone(),
        font_size: state.mono_font_size,
        font_features: terminal_font_features(terminal.font_ligatures, &features),
        line_height: (line_height > px(0.0)).then_some(line_height),
        palette,
        background: palette.background,
        border: None,
        padding: state.metrics.spacing_md(),
        radius: state.metrics.radius_lg(),
        cursor_shape: match terminal.cursor_style {
            CursorStyle::Block => CursorShape::Block,
            CursorStyle::Bar => CursorShape::Beam,
            CursorStyle::Underline => CursorShape::Underline,
        },
        cursor_blink: terminal.cursor_blink.then(|| state.metrics.cursor_blink()),
        scrollbar_width: (
            state.metrics.scrollbar_width(false),
            state.metrics.scrollbar_width(true),
        ),
        search: SearchColors {
            matched: state.theme.ui.search_match,
            active: state.theme.ui.search_match_active,
        },
    }
}
