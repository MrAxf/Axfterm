//! Esquema TOML de un tema y su resolución a [`Theme`].
//!
//! Un tema es un archivo independiente en `themes/` con `[meta]`, `[ui]` y
//! `[terminal]`. El parser valida todos los campos y señala el campo y la
//! línea de cada problema; la derivación de tokens vive en `tokens.rs`.

use serde::{Deserialize, Serialize};

use super::color::Rgb;
use super::palette::TerminalPalette;
use super::resolved::{Theme, ThemeMeta, ThemeVariant};
use super::tokens::{UiSource, UiTokens};
use crate::gpui::Hsla;

/// Longitud máxima del nombre de un tema.
const MAX_NAME_CHARS: usize = 80;

/// Documento TOML completo de un tema.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeDocument {
    /// Metadatos.
    pub meta: ThemeMetaDocument,
    /// Tokens de UI.
    pub ui: ThemeUiDocument,
    /// Paleta del terminal.
    pub terminal: ThemeTerminalDocument,
}

/// Sección `[meta]`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeMetaDocument {
    /// Nombre visible.
    pub name: String,
    /// Autor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Familia para emparejar variantes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// `light` u `dark`.
    pub variant: ThemeVariant,
}

/// Sección `[ui]`: nueve colores obligatorios y el resto opcional.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeUiDocument {
    /// Fondo.
    pub background: String,
    /// Superficie.
    pub surface: String,
    /// Superficie elevada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_raised: Option<String>,
    /// Superficie de hover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_hover: Option<String>,
    /// Superficie pulsada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_active: Option<String>,
    /// Acento de hover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_hover: Option<String>,
    /// Acento pulsado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_active: Option<String>,
    /// Pista del switch apagado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_off: Option<String>,
    /// Borde.
    pub border: String,
    /// Borde fuerte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_strong: Option<String>,
    /// Texto.
    pub text: String,
    /// Texto secundario.
    pub muted: String,
    /// Texto sutil.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtle: Option<String>,
    /// Acento.
    pub accent: String,
    /// Texto sobre acento.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_text: Option<String>,
    /// Error.
    pub danger: String,
    /// Advertencia.
    pub warning: String,
    /// Éxito.
    pub success: String,
    /// Información.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
    /// Selección.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    /// Foco.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Capa de chrome (barra de título, sidebar, barra de estado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome: Option<String>,
    /// Superficie de los laterales (sidebar y panel derecho).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<String>,
    /// Decoración git: añadido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_added: Option<String>,
    /// Decoración git: modificado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_modified: Option<String>,
    /// Decoración git: borrado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_deleted: Option<String>,
    /// Decoración git: en conflicto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_conflict: Option<String>,
    /// Búsqueda en la terminal: coincidencias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_match: Option<String>,
    /// Búsqueda en la terminal: coincidencia enfocada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_match_active: Option<String>,
}

/// Sección `[terminal]`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeTerminalDocument {
    /// Texto por defecto.
    pub foreground: String,
    /// Fondo por defecto.
    pub background: String,
    /// Cursor.
    pub cursor: String,
    /// Selección.
    pub selection: String,
    /// Texto atenuado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim_foreground: Option<String>,
    /// ANSI 0–15.
    pub ansi: Vec<String>,
}

impl ThemeDocument {
    /// Construye el documento exportable desde un tema resuelto.
    pub fn from_theme(theme: &Theme) -> Self {
        let ui = &theme.ui;
        let terminal = &theme.terminal;
        Self {
            meta: ThemeMetaDocument {
                name: theme.meta.name.clone(),
                author: theme.meta.author.clone(),
                family: Some(theme.meta.family.clone()),
                variant: theme.meta.variant,
            },
            ui: ThemeUiDocument {
                background: hex(ui.background),
                surface: hex(ui.surface),
                surface_raised: Some(hex(ui.surface_raised)),
                surface_hover: Some(hex(ui.surface_hover)),
                surface_active: Some(hex(ui.surface_active)),
                accent_hover: Some(hex(ui.accent_hover)),
                accent_active: Some(hex(ui.accent_active)),
                switch_off: Some(hex(ui.switch_off)),
                border: hex(ui.border),
                border_strong: Some(hex(ui.border_strong)),
                text: hex(ui.text),
                muted: hex(ui.muted),
                subtle: Some(hex(ui.subtle)),
                accent: hex(ui.accent),
                accent_text: Some(hex(ui.accent_text)),
                danger: hex(ui.danger),
                warning: hex(ui.warning),
                success: hex(ui.success),
                info: Some(hex(ui.info)),
                selection: Some(hex(ui.selection)),
                focus: Some(hex(ui.focus)),
                chrome: Some(hex(ui.chrome)),
                sidebar: Some(hex(ui.sidebar)),
                git_added: Some(hex(ui.git_added)),
                git_modified: Some(hex(ui.git_modified)),
                git_deleted: Some(hex(ui.git_deleted)),
                git_conflict: Some(hex(ui.git_conflict)),
                search_match: Some(hex(ui.search_match)),
                search_match_active: Some(hex(ui.search_match_active)),
            },
            terminal: ThemeTerminalDocument {
                foreground: hex(terminal.foreground),
                background: hex(terminal.background),
                cursor: hex(terminal.cursor),
                selection: hex(terminal.selection),
                dim_foreground: Some(hex(terminal.dim_foreground())),
                ansi: terminal.ansi16().iter().map(|color| hex(*color)).collect(),
            },
        }
    }
}

fn hex(color: Hsla) -> String {
    Rgb::from(color).to_hex()
}

/// Error al cargar, validar o exportar un tema.
#[derive(Clone, Debug, thiserror::Error)]
pub enum ThemeError {
    /// TOML inválido.
    #[error("{label}: {message} (línea {line}, columna {column})")]
    Parse {
        /// Archivo o nombre.
        label: String,
        /// Mensaje de `toml`.
        message: String,
        /// Línea 1-based.
        line: usize,
        /// Columna 1-based.
        column: usize,
    },
    /// Uno o más campos inválidos.
    #[error("{label}: tema inválido:\n{problems}")]
    Invalid {
        /// Archivo o nombre.
        label: String,
        /// Lista de problemas con campo y línea.
        problems: String,
    },
    /// Error de E/S.
    #[error("{path}: {message}")]
    Io {
        /// Archivo.
        path: String,
        /// Detalle.
        message: String,
    },
    /// Archivo por encima del tope.
    #[error("{path}: supera el límite de {limit} bytes")]
    TooLarge {
        /// Archivo.
        path: String,
        /// Tope.
        limit: usize,
    },
    /// No se pudo serializar al exportar.
    #[error("no se pudo serializar el tema: {message}")]
    Serialize {
        /// Detalle.
        message: String,
    },
}

/// Parsea y valida un tema desde su texto TOML. `label` identifica el origen
/// en los mensajes de error.
pub fn parse_str(source: &str, label: &str) -> Result<Theme, ThemeError> {
    let document: ThemeDocument =
        toml::from_str(source).map_err(|error| parse_error(error, source, label))?;
    resolve(document, source, label)
}

/// Acumula los problemas de validación con su línea en el TOML.
struct Fields<'a> {
    source: &'a str,
    problems: Vec<String>,
}

impl Fields<'_> {
    fn problem(&mut self, field: &str, message: &str) {
        self.problems.push(with_line(self.source, field, message));
    }

    fn color(&mut self, value: &str, field: &'static str) -> Option<Rgb> {
        match Rgb::parse(value) {
            Ok(color) => Some(color),
            Err(error) => {
                self.problem(field, &error.to_string());
                None
            }
        }
    }

    fn optional(&mut self, value: Option<&str>, field: &'static str) -> Option<Rgb> {
        value.and_then(|value| self.color(value, field))
    }
}

fn resolve(document: ThemeDocument, source: &str, label: &str) -> Result<Theme, ThemeError> {
    let mut fields = Fields {
        source,
        problems: Vec::new(),
    };

    let name = document.meta.name.trim();
    if name.is_empty() {
        fields.problem("meta.name", "el nombre no puede estar vacío");
    } else if name.chars().count() > MAX_NAME_CHARS {
        fields.problem(
            "meta.name",
            &format!("el nombre admite como máximo {MAX_NAME_CHARS} caracteres"),
        );
    }
    let family = document
        .meta
        .family
        .clone()
        .filter(|family| !family.trim().is_empty())
        .unwrap_or_else(|| derive_family(&document.meta.name));

    let ui = &document.ui;
    let required = [
        fields.color(&ui.background, "background"),
        fields.color(&ui.surface, "surface"),
        fields.color(&ui.border, "border"),
        fields.color(&ui.text, "text"),
        fields.color(&ui.muted, "muted"),
        fields.color(&ui.accent, "accent"),
        fields.color(&ui.danger, "danger"),
        fields.color(&ui.warning, "warning"),
        fields.color(&ui.success, "success"),
    ];
    let surface_raised = fields.optional(ui.surface_raised.as_deref(), "surface_raised");
    let surface_hover = fields.optional(ui.surface_hover.as_deref(), "surface_hover");
    let surface_active = fields.optional(ui.surface_active.as_deref(), "surface_active");
    let accent_hover = fields.optional(ui.accent_hover.as_deref(), "accent_hover");
    let accent_active = fields.optional(ui.accent_active.as_deref(), "accent_active");
    let switch_off = fields.optional(ui.switch_off.as_deref(), "switch_off");
    let border_strong = fields.optional(ui.border_strong.as_deref(), "border_strong");
    let subtle = fields.optional(ui.subtle.as_deref(), "subtle");
    let accent_text = fields.optional(ui.accent_text.as_deref(), "accent_text");
    let info = fields.optional(ui.info.as_deref(), "info");
    let selection = fields.optional(ui.selection.as_deref(), "selection");
    let focus = fields.optional(ui.focus.as_deref(), "focus");
    let chrome = fields.optional(ui.chrome.as_deref(), "chrome");
    let sidebar = fields.optional(ui.sidebar.as_deref(), "sidebar");
    let git_added = fields.optional(ui.git_added.as_deref(), "git_added");
    let git_modified = fields.optional(ui.git_modified.as_deref(), "git_modified");
    let git_deleted = fields.optional(ui.git_deleted.as_deref(), "git_deleted");
    let git_conflict = fields.optional(ui.git_conflict.as_deref(), "git_conflict");
    let search_match = fields.optional(ui.search_match.as_deref(), "search_match");
    let search_match_active =
        fields.optional(ui.search_match_active.as_deref(), "search_match_active");

    let terminal = &document.terminal;
    if terminal.ansi.len() != 16 {
        fields.problem(
            "ansi",
            &format!("se esperan 16 colores ANSI y hay {}", terminal.ansi.len()),
        );
    }
    let term_foreground = fields.color(&terminal.foreground, "foreground");
    let term_background = fields.color(&terminal.background, "background");
    let term_cursor = fields.color(&terminal.cursor, "cursor");
    let term_selection = fields.color(&terminal.selection, "selection");
    let term_dim = fields.optional(terminal.dim_foreground.as_deref(), "dim_foreground");
    let mut ansi = [Rgb::default(); 16];
    for (index, value) in terminal.ansi.iter().take(16).enumerate() {
        match Rgb::parse(value) {
            Ok(color) => ansi[index] = color,
            Err(error) => fields.problem("ansi", &format!("ANSI COLOR[{index}]: {error}")),
        }
    }

    let invalid = |problems: String| ThemeError::Invalid {
        label: label.to_string(),
        problems,
    };
    if !fields.problems.is_empty() {
        return Err(invalid(fields.problems.join("\n")));
    }
    // Sin problemas, cada color obligatorio parseó: los `None` son imposibles,
    // pero se tratan como error en vez de hacer `unwrap`.
    let (
        [
            Some(background),
            Some(surface),
            Some(border),
            Some(text),
            Some(muted),
            Some(accent),
            Some(danger),
            Some(warning),
            Some(success),
        ],
        Some(term_foreground),
        Some(term_background),
        Some(term_cursor),
        Some(term_selection),
    ) = (
        required,
        term_foreground,
        term_background,
        term_cursor,
        term_selection,
    )
    else {
        return Err(invalid("faltan colores obligatorios".into()));
    };

    let mut ui_source = UiSource::required(
        background, surface, border, text, muted, accent, danger, warning, success,
    );
    ui_source.surface_raised = surface_raised;
    ui_source.surface_hover = surface_hover;
    ui_source.surface_active = surface_active;
    ui_source.accent_hover = accent_hover;
    ui_source.accent_active = accent_active;
    ui_source.switch_off = switch_off;
    ui_source.border_strong = border_strong;
    ui_source.subtle = subtle;
    ui_source.accent_text = accent_text;
    ui_source.info = info;
    ui_source.selection = selection;
    ui_source.focus = focus;
    ui_source.chrome = chrome;
    ui_source.sidebar = sidebar;
    ui_source.git_added = git_added;
    ui_source.git_modified = git_modified;
    ui_source.git_deleted = git_deleted;
    ui_source.git_conflict = git_conflict;
    ui_source.search_match = search_match;
    ui_source.search_match_active = search_match_active;

    let terminal = TerminalPalette::new(
        term_foreground.to_hsla(),
        term_background.to_hsla(),
        term_cursor.to_hsla(),
        term_selection.to_hsla(),
        term_dim.unwrap_or(term_foreground).to_hsla(),
        ansi.map(Rgb::to_hsla),
    );

    Ok(Theme {
        meta: ThemeMeta {
            name: document.meta.name,
            author: document.meta.author,
            family,
            variant: document.meta.variant,
        },
        ui: UiTokens::derive(&ui_source),
        terminal,
    })
}

fn derive_family(name: &str) -> String {
    for suffix in [" Dark", " Light", " Oscuro", " Claro"] {
        if let Some(family) = name.strip_suffix(suffix) {
            return family.to_string();
        }
    }
    name.to_string()
}

fn with_line(source: &str, field: &str, message: &str) -> String {
    match line_for(source, field) {
        Some(line) => format!("  {field} (línea {line}): {message}"),
        None => format!("  {field}: {message}"),
    }
}

fn line_for(source: &str, field: &str) -> Option<usize> {
    source.lines().enumerate().find_map(|(index, line)| {
        let trimmed = line.trim_start();
        let matches = trimmed.starts_with(&format!("{field} ="))
            || trimmed.starts_with(&format!("{field}="))
            || trimmed.starts_with(&format!("{field}."));
        matches.then_some(index + 1)
    })
}

fn parse_error(error: toml::de::Error, source: &str, label: &str) -> ThemeError {
    let (line, column) = error
        .span()
        .map(|span| line_column(source, span.start))
        .unwrap_or((1, 1));
    ThemeError::Parse {
        label: label.to_string(),
        message: error.message().to_string(),
        line,
        column,
    }
}

fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(source.len());
    let before = source.get(..offset).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map(|tail| tail.chars().count() + 1)
        .unwrap_or(1);
    (line, column)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const MINIMAL: &str = r##"
[meta]
name = "Test"
variant = "dark"

[ui]
background = "#1e2127"
surface = "#21242b"
border = "#3a3f4b"
text = "#abb2bf"
muted = "#7d8594"
accent = "#61afef"
danger = "#e06c75"
warning = "#e5c07b"
success = "#98c379"

[terminal]
foreground = "#abb2bf"
background = "#1e2127"
cursor = "#61afef"
selection = "#61afef60"
ansi = [
  "#1e2127", "#e06c75", "#98c379", "#e5c07b",
  "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
  "#5c6370", "#e06c75", "#98c379", "#e5c07b",
  "#61afef", "#c678dd", "#56b6c2", "#ffffff",
]
"##;

    #[test]
    fn minimal_theme_resolves_derived_tokens() {
        let theme = parse_str(MINIMAL, "test").expect("tema válido");
        assert_eq!(theme.name(), "Test");
        assert_eq!(theme.meta.family, "Test");
        assert_eq!(
            theme.terminal.ansi(1),
            Rgb::parse("#e06c75").expect("rojo").to_hsla()
        );
        assert_eq!(theme.terminal.dim_foreground(), theme.terminal.foreground);
        assert_ne!(theme.ui.surface_raised, theme.ui.surface);
        assert!(theme.ui.accent_text != theme.ui.accent);
    }

    #[test]
    fn invalid_field_reports_the_field_and_line() {
        let source = MINIMAL.replace("accent = \"#61afef\"", "accent = \"azul\"");
        let error = parse_str(&source, "test").expect_err("debe fallar");
        let message = error.to_string();
        assert!(message.contains("accent"), "{message}");
        assert!(message.contains("(línea "), "{message}");
    }

    #[test]
    fn wrong_ansi_count_is_rejected() {
        let source = MINIMAL.replace(
            "\"#61afef\", \"#c678dd\", \"#56b6c2\", \"#ffffff\",\n]",
            "\"#61afef\", \"#c678dd\", \"#56b6c2\",\n]",
        );
        let error = parse_str(&source, "test").expect_err("debe fallar");
        assert!(error.to_string().contains("16 colores ANSI"));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let source = MINIMAL.replace("[meta]", "[meta]\nextra = 1");
        let error = parse_str(&source, "test").expect_err("debe fallar");
        assert!(matches!(error, ThemeError::Parse { .. }));
    }

    #[test]
    fn empty_name_is_rejected() {
        let source = MINIMAL.replace("name = \"Test\"", "name = \"  \"");
        let error = parse_str(&source, "test").expect_err("debe fallar");
        assert!(error.to_string().contains("meta.name"));
    }

    #[test]
    fn export_round_trips() {
        let theme = parse_str(MINIMAL, "test").expect("tema válido");
        let exported = theme.to_toml().expect("exporta");
        let reparsed = parse_str(&exported, "exportado").expect("reparsea");
        assert_eq!(theme.meta, reparsed.meta);
        assert_eq!(theme.ui.text, reparsed.ui.text);
        assert_eq!(theme.terminal.ansi(4), reparsed.terminal.ansi(4));
    }

    #[test]
    fn family_is_derived_from_the_name() {
        assert_eq!(derive_family("One Dark"), "One");
        assert_eq!(derive_family("One Light"), "One");
        assert_eq!(derive_family("Monokai"), "Monokai");
    }
}
