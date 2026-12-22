//! Tabla de ajustes del panel: sección, grupo, textos, control y cómo leer,
//! comparar y copiar cada valor de la config.
//!
//! Es la única fuente de las filas, de la búsqueda y de la lista de cambios:
//! un ajuste nuevo se añade aquí y aparece en los tres sitios. Sin GPUI.

use axf_config::{Config, CursorStyle};

use super::draft::{SettingsDraft, SettingsSection};

/// Grupo de las opciones que el panel enseña pero no edita.
pub(crate) const CONFIG_ONLY: &str = "Solo en config.toml";
/// Fuente sin elegir: la cadena recomendada.
pub(crate) const DEFAULT_FONT: &str = "Recomendada";

/// Selector de fuente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontSlot {
    Ui,
    Terminal,
}

/// Slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SliderSlot {
    UiSize,
    UiScale,
    TermSize,
    LineHeight,
    Scrollback,
    ImageMemory,
    Scan,
}

/// Control de una fila.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Control {
    /// Rejilla de temas: la pinta la sección Apariencia.
    Theme,
    /// Oscuro o claro del mismo tema.
    Variant,
    Font(FontSlot),
    Slider(SliderSlot),
    Switch {
        get: fn(&Config) -> bool,
        set: fn(&mut SettingsDraft, bool),
    },
    CursorStyle,
    /// Patrones excluidos del explorador, en chips.
    Exclude,
    /// Solo lectura: se edita en `config.toml`.
    ReadOnly,
}

/// Dónde se pinta un ajuste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Fila en la tarjeta de un grupo.
    Group(&'static str),
    /// Interruptor principal, junto al título de la sección.
    Master,
    /// Lo coloca su sección a mano.
    Custom,
}

/// Cómo comparar y copiar el valor entre dos configs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    pub(crate) same: fn(&Config, &Config) -> bool,
    pub(crate) copy: fn(&Config, &mut Config),
}

/// Un ajuste.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Setting {
    /// Clave en `config.toml` (`ui.font_size`).
    pub(crate) key: &'static str,
    pub(crate) section: SettingsSection,
    pub(crate) place: Place,
    pub(crate) label: &'static str,
    pub(crate) help: &'static str,
    pub(crate) control: Control,
    /// Interruptor del que depende: apagado, la fila se atenúa.
    pub(crate) depends: Option<fn(&Config) -> bool>,
    /// Valor para mostrar.
    pub(crate) show: fn(&Config) -> String,
    /// `None` en los que solo se leen o derivan de otro.
    pub(crate) field: Option<Field>,
    /// Se ve en las terminales o en la interfaz sin guardar.
    pub(crate) live: bool,
}

impl Setting {
    /// Ajuste de una clave.
    pub(crate) fn find(key: &str) -> Option<&'static Self> {
        SETTINGS.iter().find(|setting| setting.key == key)
    }

    /// Interruptor principal de una sección.
    pub(crate) fn master(section: SettingsSection) -> Option<&'static Self> {
        SETTINGS
            .iter()
            .find(|setting| setting.section == section && setting.place == Place::Master)
    }

    /// `true` si vale distinto en las dos configs.
    pub(crate) fn differs(&self, a: &Config, b: &Config) -> bool {
        self.field.is_some_and(|field| !(field.same)(a, b))
    }

    /// `true` si se puede cambiar con esta config.
    pub(crate) fn enabled(&self, config: &Config) -> bool {
        self.depends.is_none_or(|depends| depends(config))
    }

    /// Nombre del grupo, si está en uno.
    pub(crate) fn group(&self) -> Option<&'static str> {
        match self.place {
            Place::Group(group) => Some(group),
            Place::Master | Place::Custom => None,
        }
    }
}

/// Grupos de una sección, en el orden de la tabla.
pub(crate) fn groups(section: SettingsSection) -> Vec<&'static str> {
    let mut groups = Vec::new();
    for group in SETTINGS
        .iter()
        .filter(|setting| setting.section == section)
        .filter_map(Setting::group)
    {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

/// Forma del cursor y su nombre, en el orden del control.
pub(crate) const CURSOR_STYLES: [(CursorStyle, &str); 3] = [
    (CursorStyle::Block, "Bloque"),
    (CursorStyle::Bar, "Barra"),
    (CursorStyle::Underline, "Subrayado"),
];

fn yes_no(value: bool) -> String {
    if value { "Sí" } else { "No" }.to_owned()
}

fn font(family: Option<&str>) -> String {
    family.unwrap_or(DEFAULT_FONT).to_owned()
}

fn seconds(millis: u64) -> String {
    format!("{:.1} s", millis as f32 / 1000.0)
}

/// `10000` → `10.000`.
pub(crate) fn thousands(value: u32) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

fn cursor_label(style: CursorStyle) -> String {
    CURSOR_STYLES
        .iter()
        .find(|(candidate, _)| *candidate == style)
        .map_or_else(String::new, |(_, label)| (*label).to_owned())
}

fn or_none(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() { "ninguno" } else { text }.to_owned()
}

/// Campo de la config: comparar y copiar.
macro_rules! field {
    ($($path:ident).+) => {
        Some(Field {
            same: |a, b| a.$($path).+ == b.$($path).+,
            copy: |from, to| to.$($path).+ = from.$($path).+.clone(),
        })
    };
}

/// Interruptor sobre un campo booleano, con su setter del borrador.
macro_rules! switch {
    ($key:literal, $section:ident, $place:expr, $label:literal, $help:literal,
     $($path:ident).+, $set:ident $(, depends $depends:expr)? $(, live $live:literal)?) => {
        Setting {
            key: $key,
            section: SettingsSection::$section,
            place: $place,
            label: $label,
            help: $help,
            control: Control::Switch {
                get: |config| config.$($path).+,
                set: SettingsDraft::$set,
            },
            show: |config| yes_no(config.$($path).+),
            field: field!($($path).+),
            $(depends: Some($depends),)?
            $(live: $live,)?
            ..BLANK
        }
    };
}

/// Opción de solo lectura.
macro_rules! read_only {
    ($key:literal, $section:ident, $label:literal, $show:expr) => {
        Setting {
            key: $key,
            section: SettingsSection::$section,
            place: Place::Group(CONFIG_ONLY),
            label: $label,
            show: $show,
            ..BLANK
        }
    };
}

/// Base para no repetir los campos vacíos.
const BLANK: Setting = Setting {
    key: "",
    section: SettingsSection::Appearance,
    place: Place::Custom,
    label: "",
    help: "",
    control: Control::ReadOnly,
    depends: None,
    show: |_| String::new(),
    field: None,
    live: false,
};

const TEXT_SCALE: Place = Place::Group("Texto y escala");
const TERM_TEXT: Place = Place::Group("Texto");

/// Todos los ajustes, en el orden en que se pintan.
pub(crate) static SETTINGS: &[Setting] = &[
    Setting {
        key: "ui.theme",
        label: "Tema",
        control: Control::Theme,
        show: |config| config.ui.theme.clone(),
        field: field!(ui.theme),
        live: true,
        ..BLANK
    },
    Setting {
        key: "ui.variant",
        label: "Variante",
        help: "Versión clara u oscura del mismo tema",
        control: Control::Variant,
        ..BLANK
    },
    Setting {
        key: "ui.font_family",
        place: TEXT_SCALE,
        label: "Fuente de la interfaz",
        control: Control::Font(FontSlot::Ui),
        show: |config| font(config.ui.font_family.as_deref()),
        field: field!(ui.font_family),
        live: true,
        ..BLANK
    },
    Setting {
        key: "ui.font_size",
        place: TEXT_SCALE,
        label: "Tamaño",
        help: "El espaciado se deriva de él",
        control: Control::Slider(SliderSlot::UiSize),
        show: |config| format!("{} px", config.ui.font_size),
        field: field!(ui.font_size),
        live: true,
        ..BLANK
    },
    Setting {
        key: "ui.scale",
        place: TEXT_SCALE,
        label: "Escala",
        help: "Se suma al DPI del monitor",
        control: Control::Slider(SliderSlot::UiScale),
        show: |config| format!("{:.0} %", config.ui.scale * 100.0),
        field: field!(ui.scale),
        live: true,
        ..BLANK
    },
    Setting {
        key: "terminal.font_family",
        section: SettingsSection::Terminal,
        place: TERM_TEXT,
        label: "Fuente",
        help: "Monoespaciada; los glifos que falten salen de la de respaldo",
        control: Control::Font(FontSlot::Terminal),
        show: |config| font(config.terminal.font_family.as_deref()),
        field: field!(terminal.font_family),
        live: true,
        ..BLANK
    },
    Setting {
        key: "terminal.font_size",
        section: SettingsSection::Terminal,
        place: TERM_TEXT,
        label: "Tamaño",
        control: Control::Slider(SliderSlot::TermSize),
        show: |config| format!("{} px", config.terminal.font_size),
        field: field!(terminal.font_size),
        live: true,
        ..BLANK
    },
    Setting {
        key: "terminal.line_height",
        section: SettingsSection::Terminal,
        place: TERM_TEXT,
        label: "Interlineado",
        control: Control::Slider(SliderSlot::LineHeight),
        show: |config| format!("{:.2}×", config.terminal.line_height),
        field: field!(terminal.line_height),
        live: true,
        ..BLANK
    },
    switch!(
        "terminal.font_ligatures",
        Terminal,
        TERM_TEXT,
        "Ligaduras",
        "=> != -> si la fuente las trae",
        terminal.font_ligatures,
        set_font_ligatures,
        live true
    ),
    Setting {
        key: "terminal.cursor_style",
        section: SettingsSection::Terminal,
        place: Place::Group("Cursor"),
        label: "Forma",
        help: "Mientras el programa no pida otra",
        control: Control::CursorStyle,
        show: |config| cursor_label(config.terminal.cursor_style),
        field: field!(terminal.cursor_style),
        live: true,
        ..BLANK
    },
    switch!(
        "terminal.cursor_blink",
        Terminal,
        Place::Group("Cursor"),
        "Parpadeo",
        "",
        terminal.cursor_blink,
        set_cursor_blink,
        live true
    ),
    Setting {
        key: "terminal.scrollback_lines",
        section: SettingsSection::Terminal,
        place: Place::Group("Historial"),
        label: "Líneas por terminal",
        help: "Solo en terminales nuevas",
        control: Control::Slider(SliderSlot::Scrollback),
        show: |config| thousands(config.terminal.scrollback_lines),
        field: field!(terminal.scrollback_lines),
        ..BLANK
    },
    switch!(
        "terminal.link_paths",
        Terminal,
        Place::Group("Enlaces"),
        "Rutas clicables",
        "Además de URLs: src/main.rs:42, C:\\x\\y.txt…",
        terminal.link_paths,
        set_link_paths
    ),
    switch!(
        "terminal.link_require_ctrl",
        Terminal,
        Place::Group("Enlaces"),
        "Exigir Ctrl para abrir con el ratón",
        "",
        terminal.link_require_ctrl,
        set_link_require_ctrl
    ),
    switch!(
        "terminal.inline_images",
        Terminal,
        Place::Group("Imágenes"),
        "Mostrar imágenes",
        "Kitty graphics y Sixel, en terminales nuevas",
        terminal.inline_images,
        set_inline_images
    ),
    Setting {
        key: "terminal.image_memory_mb",
        section: SettingsSection::Terminal,
        place: Place::Group("Imágenes"),
        label: "Memoria máxima por terminal",
        control: Control::Slider(SliderSlot::ImageMemory),
        depends: Some(|config| config.terminal.inline_images),
        show: |config| format!("{} MiB", config.terminal.image_memory_mb),
        field: field!(terminal.image_memory_mb),
        ..BLANK
    },
    switch!(
        "agents.enabled",
        Agents,
        Place::Master,
        "Detectar agentes",
        "",
        agents.enabled,
        set_agents_enabled
    ),
    switch!(
        "agents.notify_on_attention",
        Agents,
        Place::Group("Detección"),
        "Avisar cuando un agente te necesita",
        "",
        agents.notify_on_attention,
        set_notify_on_attention,
        depends | config | config.agents.enabled
    ),
    Setting {
        key: "agents.scan_interval_ms",
        section: SettingsSection::Agents,
        place: Place::Group("Detección"),
        label: "Intervalo de escaneo",
        help: "Cada cuánto se revisan los procesos",
        control: Control::Slider(SliderSlot::Scan),
        depends: Some(|config| config.agents.enabled),
        show: |config| seconds(config.agents.scan_interval_ms),
        field: field!(agents.scan_interval_ms),
        ..BLANK
    },
    switch!(
        "agents.show_quota",
        Agents,
        Place::Group("Interfaz"),
        "Cuota de la suscripción",
        "Solo con datos locales del CLI (hoy, Codex)",
        agents.show_quota,
        set_show_quota
    ),
    switch!(
        "agents.fullscreen_tui",
        Agents,
        Place::Group("Interfaz"),
        "Pantalla completa",
        "Claude Code ocupa todo el alto con su propio scroll, en pestañas nuevas",
        agents.fullscreen_tui,
        set_fullscreen_tui
    ),
    read_only!(
        "agents.custom",
        Agents,
        "Agentes personalizados",
        |config| {
            let labels: Vec<&str> = config
                .agents
                .custom
                .iter()
                .map(|agent| agent.label.as_str())
                .collect();
            or_none(&labels.join(", "))
        }
    ),
    switch!(
        "files.show_hidden",
        Files,
        Place::Group("Explorador"),
        "Mostrar archivos ocultos",
        "",
        files.show_hidden,
        set_files_show_hidden
    ),
    switch!(
        "files.respect_gitignore",
        Files,
        Place::Group("Explorador"),
        "Ocultar lo que ignora .gitignore",
        "En WSL: node_modules, target, __pycache__ y .venv",
        files.respect_gitignore,
        set_files_respect_gitignore
    ),
    Setting {
        key: "files.exclude",
        section: SettingsSection::Files,
        place: Place::Group("Explorador"),
        label: "Excluir siempre",
        help: "Nombres o patrones; Enter o coma para añadir",
        control: Control::Exclude,
        show: |config| or_none(&config.files.exclude.join(", ")),
        field: field!(files.exclude),
        ..BLANK
    },
    switch!(
        "files.builtin_rules",
        Files,
        Place::Custom,
        "Usar las reglas integradas",
        "",
        files.builtin_rules,
        set_files_builtin_rules
    ),
    switch!(
        "containers.enabled",
        Containers,
        Place::Master,
        "Mostrar contenedores",
        "",
        containers.enabled,
        set_containers_enabled
    ),
    switch!(
        "containers.show_stopped",
        Containers,
        Place::Group("Lista"),
        "Incluir los detenidos",
        "",
        containers.show_stopped,
        set_containers_show_stopped,
        depends | config | config.containers.enabled
    ),
    read_only!("containers.cli", Containers, "CLI", |config| config
        .containers
        .cli
        .to_string()),
    read_only!("containers.refresh_ms", Containers, "Relectura", |config| {
        seconds(config.containers.refresh_ms)
    }),
    read_only!(
        "containers.logs_tail",
        Containers,
        "Líneas de logs",
        |config| { config.containers.logs_tail.to_string() }
    ),
    switch!(
        "ports.enabled",
        Ports,
        Place::Master,
        "Mostrar puertos",
        "",
        ports.enabled,
        set_ports_enabled
    ),
    switch!(
        "ports.show_system",
        Ports,
        Place::Group("Lista"),
        "Incluir procesos del sistema",
        "Al ver los puertos de todo el equipo",
        ports.show_system,
        set_ports_show_system,
        depends | config | config.ports.enabled
    ),
    read_only!("ports.refresh_ms", Ports, "Relectura", |config| seconds(
        config.ports.refresh_ms
    )),
    switch!(
        "git.enabled",
        Git,
        Place::Master,
        "Usar Git",
        "",
        git.enabled,
        set_git_enabled
    ),
    switch!(
        "git.explorer_decorations",
        Git,
        Place::Group("Dónde se ve"),
        "Estado en el explorador",
        "Color y letra en cada archivo",
        git.explorer_decorations,
        set_git_explorer_decorations,
        depends | config | config.git.enabled
    ),
    switch!(
        "git.sidebar_branch",
        Git,
        Place::Group("Dónde se ve"),
        "Rama en la barra lateral",
        "",
        git.sidebar_branch,
        set_git_sidebar_branch,
        depends | config | config.git.enabled
    ),
    switch!(
        "git.conventional_commits",
        Git,
        Place::Group("Commit"),
        "Commit guiado",
        "Conventional Commits: tipo, ámbito, descripción, cuerpo y footers",
        git.conventional_commits,
        set_git_conventional_commits,
        depends | config | config.git.enabled
    ),
    read_only!("git.binary", Git, "Ejecutable", |config| config
        .git
        .binary
        .clone()),
    read_only!("git.pager", Git, "Paginador", |config| or_none(
        &config.git.pager
    )),
    read_only!(
        "git.refresh_ms",
        Git,
        "Sondeo sin watcher (WSL)",
        |config| { seconds(config.git.refresh_ms) }
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_labels_are_not_empty() {
        let mut keys = std::collections::HashSet::new();
        for setting in SETTINGS {
            assert!(keys.insert(setting.key), "clave repetida: {}", setting.key);
            assert!(!setting.label.is_empty(), "{}", setting.key);
        }
    }

    #[test]
    fn switches_read_what_they_write() {
        for setting in SETTINGS {
            let Control::Switch { get, set } = setting.control else {
                continue;
            };
            let mut draft = SettingsDraft::new(Config::default(), None);
            let before = get(draft.config());
            set(&mut draft, !before);
            assert_eq!(get(draft.config()), !before, "{}", setting.key);
            assert!(
                setting.differs(draft.base(), draft.config()),
                "{}",
                setting.key
            );
        }
    }

    #[test]
    fn sections_of_the_right_dock_have_a_master_switch() {
        for section in [
            SettingsSection::Agents,
            SettingsSection::Containers,
            SettingsSection::Ports,
            SettingsSection::Git,
        ] {
            assert!(Setting::master(section).is_some(), "{section:?}");
        }
        assert!(Setting::master(SettingsSection::Terminal).is_none());
    }

    #[test]
    fn groups_keep_the_order_of_the_table() {
        assert_eq!(
            groups(SettingsSection::Terminal),
            ["Texto", "Cursor", "Historial", "Enlaces", "Imágenes"]
        );
    }

    #[test]
    fn dependent_rows_follow_their_switch() {
        let mut config = Config::default();
        let memory = Setting::find("terminal.image_memory_mb").expect("existe");
        assert!(memory.enabled(&config));
        config.terminal.inline_images = false;
        assert!(!memory.enabled(&config));
    }

    #[test]
    fn values_are_formatted_for_reading() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(1_000), "1.000");
        assert_eq!(thousands(50_000), "50.000");
        let config = Config::default();
        let show = |key: &str| (Setting::find(key).expect("existe").show)(&config);
        assert_eq!(show("ui.font_family"), "Recomendada");
        assert_eq!(show("ui.scale"), "100 %");
        assert_eq!(show("terminal.cursor_style"), "Bloque");
        assert_eq!(show("files.exclude"), "ninguno");
    }
}
