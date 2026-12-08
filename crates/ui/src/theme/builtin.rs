//! Temas built-in embebidos en el binario.
//!
//! Son archivos TOML normales: el mismo loader que los temas de usuario los
//! valida y los tests garantizan que todos parsean.

use super::{Theme, ThemeCatalog, parse_str};

/// Un tema embebido y su fuente TOML.
#[derive(Clone, Copy, Debug)]
pub struct BuiltinTheme {
    /// Nombre visible (debe coincidir con `[meta].name`).
    pub name: &'static str,
    /// Contenido TOML.
    pub source: &'static str,
}

/// Temas incluidos en v0.1.
pub const BUILTIN_THEMES: &[BuiltinTheme] = &[
    BuiltinTheme {
        name: "One Dark",
        source: include_str!("../../assets/themes/one-dark.toml"),
    },
    BuiltinTheme {
        name: "One Light",
        source: include_str!("../../assets/themes/one-light.toml"),
    },
    BuiltinTheme {
        name: "Monokai",
        source: include_str!("../../assets/themes/monokai.toml"),
    },
    BuiltinTheme {
        name: "Monokai Light",
        source: include_str!("../../assets/themes/monokai-light.toml"),
    },
    BuiltinTheme {
        name: "Cobalt2",
        source: include_str!("../../assets/themes/cobalt2.toml"),
    },
    BuiltinTheme {
        name: "Cobalt2 Light",
        source: include_str!("../../assets/themes/cobalt2-light.toml"),
    },
];

/// Carga los built-in; un built-in roto se omite (los tests lo detectan).
pub fn load_builtins() -> ThemeCatalog {
    let mut catalog = ThemeCatalog::default();
    for builtin in BUILTIN_THEMES {
        match parse_str(builtin.source, builtin.name) {
            Ok(theme) => catalog.themes.push(theme),
            Err(error) => catalog.errors.push(error),
        }
    }
    catalog
}

/// Busca un built-in por nombre.
pub fn builtin(name: &str) -> Option<Theme> {
    BUILTIN_THEMES
        .iter()
        .find(|builtin| builtin.name == name)
        .and_then(|builtin| parse_str(builtin.source, builtin.name).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color::Rgb;

    #[test]
    fn every_builtin_parses() {
        let catalog = load_builtins();
        assert!(
            catalog.errors.is_empty(),
            "built-in inválido: {:?}",
            catalog.errors
        );
        assert_eq!(catalog.themes.len(), BUILTIN_THEMES.len());
        for builtin in BUILTIN_THEMES {
            assert!(
                catalog.find(builtin.name).is_some(),
                "falta {}",
                builtin.name
            );
        }
    }

    #[test]
    fn required_families_have_both_variants() {
        let catalog = load_builtins();
        for family in ["One", "Monokai", "Cobalt2"] {
            assert!(
                catalog
                    .themes
                    .iter()
                    .any(|theme| theme.meta.family == family && theme.meta.variant.is_dark()),
                "falta la variante oscura de {family}"
            );
            assert!(
                catalog
                    .themes
                    .iter()
                    .any(|theme| theme.meta.family == family && !theme.meta.variant.is_dark()),
                "falta la variante clara de {family}"
            );
        }
    }

    #[test]
    fn builtin_text_passes_aa_contrast() {
        for entry in BUILTIN_THEMES {
            let theme = builtin(entry.name).expect("built-in parsea");
            let background = Rgb::from(theme.ui.background);
            let text = Rgb::from(theme.ui.text);
            let muted = Rgb::from(theme.ui.muted);
            assert!(
                text.contrast(background) >= 4.5,
                "{}: texto {:.2}",
                entry.name,
                text.contrast(background)
            );
            assert!(
                muted.contrast(background) >= 4.5,
                "{}: muted {:.2}",
                entry.name,
                muted.contrast(background)
            );
            let accent = Rgb::from(theme.ui.accent);
            let accent_text = Rgb::from(theme.ui.accent_text);
            assert!(
                accent_text.contrast(accent) >= 4.5,
                "{}: acento {:.2}",
                entry.name,
                accent_text.contrast(accent)
            );
            let subtle = Rgb::from(theme.ui.subtle);
            for (surface, name) in [
                (background, "fondo"),
                (Rgb::from(theme.ui.chrome), "chrome"),
                (Rgb::from(theme.ui.sidebar), "laterales"),
                (Rgb::from(theme.ui.surface_raised), "popover"),
            ] {
                assert!(
                    subtle.contrast(surface) >= 4.5,
                    "{}: subtle sobre {name} {:.2}",
                    entry.name,
                    subtle.contrast(surface)
                );
            }
            assert_ne!(
                theme.ui.warning, theme.ui.accent,
                "{}: advertencia y acento deben distinguirse",
                entry.name
            );
            let focus = Rgb::from(theme.ui.focus);
            assert!(
                focus.contrast(background) >= 3.0,
                "{}: foco {:.2}",
                entry.name,
                focus.contrast(background)
            );
        }
    }

    #[test]
    fn builtin_interaction_surfaces_are_distinct_and_readable() {
        for entry in BUILTIN_THEMES {
            let theme = builtin(entry.name).expect("built-in parsea");
            assert_ne!(
                theme.ui.surface_hover, theme.ui.surface_raised,
                "{}: hover y superficie elevada no pueden coincidir",
                entry.name
            );
            assert_ne!(
                theme.ui.accent_hover, theme.ui.accent,
                "{}: hover de acento no puede coincidir con el acento",
                entry.name
            );
            assert_ne!(
                theme.ui.switch_off, theme.ui.accent,
                "{}: el switch apagado no puede usar el acento",
                entry.name
            );

            let text = Rgb::from(theme.ui.text);
            for (label, surface) in [
                ("surface_hover", theme.ui.surface_hover),
                ("surface_active", theme.ui.surface_active),
            ] {
                assert!(
                    text.contrast(Rgb::from(surface)) >= 4.5,
                    "{}: texto sobre {label}",
                    entry.name
                );
            }
            let accent_text = Rgb::from(theme.ui.accent_text);
            for (label, surface) in [
                ("accent_hover", theme.ui.accent_hover),
                ("accent_active", theme.ui.accent_active),
            ] {
                assert!(
                    accent_text.contrast(Rgb::from(surface)) >= 4.5,
                    "{}: texto de acento sobre {label}",
                    entry.name
                );
            }
        }
    }

    #[test]
    fn builtin_layers_are_distinct_and_readable() {
        for entry in BUILTIN_THEMES {
            let theme = builtin(entry.name).expect("built-in parsea");
            let ui = theme.ui;
            let chrome = Rgb::from(ui.chrome);
            assert_ne!(ui.chrome, ui.background, "{}: chrome = lienzo", entry.name);
            for (label, token, minimum) in [("texto", ui.text, 4.5), ("muted", ui.muted, 4.0)] {
                let ratio = Rgb::from(token).contrast(chrome);
                assert!(
                    ratio >= minimum,
                    "{}: {label} sobre chrome {ratio:.2}",
                    entry.name
                );
            }
            for (label, surface) in [
                ("chrome_hover", ui.chrome_hover),
                ("chrome_active", ui.chrome_active),
                ("sidebar", ui.sidebar),
                ("sidebar_hover", ui.sidebar_hover),
                ("sidebar_active", ui.sidebar_active),
                (
                    "accent_soft",
                    Rgb::from(ui.accent_soft).over(chrome).to_hsla(),
                ),
            ] {
                let ratio = Rgb::from(ui.text).contrast(Rgb::from(surface));
                assert!(
                    ratio >= 4.5,
                    "{}: texto sobre {label} {ratio:.2}",
                    entry.name
                );
            }
        }
    }

    #[test]
    fn builtin_terminal_palette_comes_from_the_toml_and_is_readable() {
        for entry in BUILTIN_THEMES {
            let theme = builtin(entry.name).expect("built-in parsea");
            let terminal = theme.terminal;
            let background = Rgb::from(terminal.background);
            assert!(
                Rgb::from(terminal.foreground).contrast(background) >= 4.5,
                "{}: texto del terminal",
                entry.name
            );
            let distinct: std::collections::HashSet<_> = terminal
                .ansi16()
                .iter()
                .map(|color| Rgb::from(*color))
                .collect();
            assert!(distinct.len() >= 8, "{}: paleta ANSI pobre", entry.name);
        }
        let dark = builtin("One Dark").expect("One Dark");
        let light = builtin("One Light").expect("One Light");
        assert_ne!(dark.terminal.ansi(0), light.terminal.ansi(0));
    }

    #[test]
    fn builtin_selected_text_remains_readable_on_ui_surfaces() {
        for entry in BUILTIN_THEMES {
            let theme = builtin(entry.name).expect("built-in parsea");
            let text = Rgb::from(theme.ui.text);
            let selection = Rgb::from(theme.ui.selection);
            for surface in [
                theme.ui.background,
                theme.ui.surface,
                theme.ui.surface_raised,
            ] {
                let selected = selection.over(Rgb::from(surface));
                assert!(
                    text.contrast(selected) >= 4.5,
                    "{}: texto seleccionado {:.2}",
                    entry.name,
                    text.contrast(selected)
                );
            }
        }
    }
}
