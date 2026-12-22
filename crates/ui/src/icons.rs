//! Registro de iconos vendorizados.
//!
//! Una sola tabla es la fuente de verdad: cada icono tiene un id estable
//! (`ui/<nombre-tabler>`, `brand/<marca>`, `app/axfterm`), la ruta que GPUI
//! pide al `AssetSource` y los bytes SVG embebidos. Las constantes son la
//! ruta, lista para `svg().path(...)`; la config y los perfiles guardan el id
//! y lo resuelven con [`by_id`].
//!
//! - `ui/*`: Tabler outline (MIT), tintados por token.
//! - `brand/*`: simple-icons (CC0) o Tabler cuando la marca no existe allí;
//!   su color, si lo tiene, vive en [`crate::brand`].

/// Un icono embebido.
#[derive(Clone, Copy, Debug)]
pub struct IconEntry {
    /// Id estable (`brand/claude`), apto para config y sesión.
    pub id: &'static str,
    /// Ruta servida por [`crate::Assets`].
    pub path: &'static str,
    /// Contenido SVG.
    pub(crate) bytes: &'static [u8],
}

macro_rules! icons {
    ($($(#[doc = $doc:literal])* $name:ident = $id:literal => $path:literal;)*) => {
        $(
            $(#[doc = $doc])*
            pub const $name: &str = $path;
        )*

        /// Todos los iconos, en orden de declaración.
        pub const REGISTRY: &[IconEntry] = &[
            $(IconEntry {
                id: $id,
                path: $path,
                bytes: include_bytes!(concat!("../assets/", $path)),
            }),*
        ];
    };
}

icons! {
    /// Marca de Axfterm (monocroma, tintada por el tema).
    AXFTERM = "app/axfterm" => "brand/axfterm-mark.svg";
    /// Logotipo «AXFTERM» sin el cursor final (monocromo).
    AXFTERM_WORDMARK = "app/axfterm-wordmark" => "brand/axfterm-wordmark.svg";
    /// Cursor `_` del logotipo, con el mismo viewBox para apilarlo encima.
    AXFTERM_CURSOR = "app/axfterm-cursor" => "brand/axfterm-cursor.svg";

    /// Terminal (pestañas y sidebar).
    TERMINAL = "ui/terminal-2" => "icons/tabler/terminal-2.svg";
    /// Rama git de un proyecto en la sidebar.
    BRANCH = "ui/branch" => "icons/tabler/git-branch.svg";
    /// Prompt de terminal sin marco.
    TERMINAL_PROMPT = "ui/terminal" => "icons/tabler/terminal.svg";
    /// Asa para arrastrar una fila.
    GRIP = "ui/grip-vertical" => "icons/tabler/grip-vertical.svg";
    /// Alternar la sidebar.
    SIDEBAR = "ui/layout-sidebar" => "icons/tabler/layout-sidebar.svg";
    /// Plegar la sidebar.
    SIDEBAR_COLLAPSE = "ui/layout-sidebar-left-collapse" => "icons/tabler/layout-sidebar-left-collapse.svg";
    /// Desplegar la sidebar.
    SIDEBAR_EXPAND = "ui/layout-sidebar-left-expand" => "icons/tabler/layout-sidebar-left-expand.svg";
    /// Plegar el panel derecho.
    DOCK_COLLAPSE = "ui/layout-sidebar-right-collapse" => "icons/tabler/layout-sidebar-right-collapse.svg";
    /// Desplegar el panel derecho.
    DOCK_EXPAND = "ui/layout-sidebar-right-expand" => "icons/tabler/layout-sidebar-right-expand.svg";
    /// Ajustes.
    SETTINGS = "ui/settings" => "icons/tabler/settings.svg";
    /// Nuevo (proyecto, pestaña, panel).
    PLUS = "ui/plus" => "icons/tabler/plus.svg";
    /// Cerrar pestaña o panel.
    CLOSE = "ui/x" => "icons/tabler/x.svg";
    /// Minimizar la ventana.
    WINDOW_MINIMIZE = "ui/minus" => "icons/tabler/minus.svg";
    /// Maximizar la ventana.
    WINDOW_MAXIMIZE = "ui/square" => "icons/tabler/square.svg";
    /// Proyecto desplegado.
    CHEVRON_DOWN = "ui/chevron-down" => "icons/tabler/chevron-down.svg";
    /// Proyecto plegado.
    CHEVRON_RIGHT = "ui/chevron-right" => "icons/tabler/chevron-right.svg";
    /// Overflow a la izquierda.
    CHEVRON_LEFT = "ui/chevron-left" => "icons/tabler/chevron-left.svg";
    /// Chevron hacia arriba (menús, scroll).
    CHEVRON_UP = "ui/chevron-up" => "icons/tabler/chevron-up.svg";
    /// Proyecto de la sidebar.
    FOLDER = "ui/folder" => "icons/tabler/folder.svg";
    /// Carpeta abierta.
    FOLDER_OPEN = "ui/folder-open" => "icons/tabler/folder-open.svg";
    /// Añadir proyecto.
    FOLDER_PLUS = "ui/folder-plus" => "icons/tabler/folder-plus.svg";
    /// Split de izquierda a derecha.
    SPLIT_HORIZONTAL = "ui/layout-columns" => "icons/tabler/layout-columns.svg";
    /// Split de arriba a abajo.
    SPLIT_VERTICAL = "ui/layout-rows" => "icons/tabler/layout-rows.svg";
    /// Dos columnas (grupo de paneles).
    COLUMNS = "ui/columns-2" => "icons/tabler/columns-2.svg";
    /// Renombrar.
    RENAME = "ui/pencil" => "icons/tabler/pencil.svg";
    /// Duplicar.
    DUPLICATE = "ui/copy" => "icons/tabler/copy.svg";
    /// Zoom temporal del panel.
    ZOOM = "ui/maximize" => "icons/tabler/maximize.svg";
    /// Rearrancar una terminal.
    RESTART = "ui/refresh" => "icons/tabler/refresh.svg";
    /// Buscar.
    SEARCH = "ui/search" => "icons/tabler/search.svg";
    /// Filtrar.
    FILTER = "ui/filter" => "icons/tabler/filter.svg";
    /// Paleta de comandos.
    COMMAND = "ui/command" => "icons/tabler/command.svg";
    /// Más acciones.
    DOTS = "ui/dots" => "icons/tabler/dots.svg";
    /// Variante clara.
    SUN = "ui/sun" => "icons/tabler/sun.svg";
    /// Variante oscura.
    MOON = "ui/moon" => "icons/tabler/moon.svg";
    /// Tema.
    PALETTE = "ui/palette" => "icons/tabler/palette.svg";
    /// Menú.
    MENU = "ui/menu-2" => "icons/tabler/menu-2.svg";
    /// Teclado / atajos.
    KEYBOARD = "ui/keyboard" => "icons/tabler/keyboard.svg";
    /// Persona.
    USER = "ui/user" => "icons/tabler/user.svg";
    /// Tipografía.
    TYPOGRAPHY = "ui/typography" => "icons/tabler/typography.svg";
    /// Apariencia del sistema.
    DEVICE_DESKTOP = "ui/device-desktop" => "icons/tabler/device-desktop.svg";
    /// Enlace externo.
    EXTERNAL_LINK = "ui/external-link" => "icons/tabler/external-link.svg";
    /// Accesible desde la red.
    WORLD = "ui/world" => "icons/tabler/world.svg";
    /// Importar.
    FILE_IMPORT = "ui/file-import" => "icons/tabler/file-import.svg";
    /// Exportar.
    FILE_EXPORT = "ui/file-export" => "icons/tabler/file-export.svg";
    /// Confirmación.
    CHECK = "ui/check" => "icons/tabler/check.svg";
    /// Punto neutro / inactivo.
    CIRCLE = "ui/circle" => "icons/tabler/circle.svg";
    /// Punto relleno (Tabler filled).
    CIRCLE_FILLED = "ui/circle-filled" => "icons/tabler/circle-filled.svg";
    /// Terminado con éxito.
    CIRCLE_CHECK = "ui/circle-check" => "icons/tabler/circle-check.svg";
    /// Terminado con error.
    CIRCLE_X = "ui/circle-x" => "icons/tabler/circle-x.svg";
    /// Atención requerida.
    ALERT_CIRCLE = "ui/alert-circle" => "icons/tabler/alert-circle.svg";
    /// Aviso.
    ALERT_TRIANGLE = "ui/alert-triangle" => "icons/tabler/alert-triangle.svg";
    /// Información.
    INFO_CIRCLE = "ui/info-circle" => "icons/tabler/info-circle.svg";
    /// Proceso en ejecución.
    PLAYER_PLAY = "ui/player-play" => "icons/tabler/player-play.svg";
    /// Proceso pausado.
    PLAYER_PAUSE = "ui/player-pause" => "icons/tabler/player-pause.svg";
    /// Proceso detenido.
    STOP = "ui/player-stop" => "icons/tabler/player-stop.svg";
    /// Trabajo en curso (spinner).
    LOADER = "ui/loader-2" => "icons/tabler/loader-2.svg";
    /// Notificación.
    BELL = "ui/bell" => "icons/tabler/bell.svg";
    /// Notificaciones silenciadas.
    BELL_OFF = "ui/bell-off" => "icons/tabler/bell-off.svg";
    /// Agente genérico o definido por el usuario.
    ROBOT = "ui/robot" => "icons/tabler/robot.svg";
    /// Lanzar / despegar.
    ROCKET = "ui/rocket" => "icons/tabler/rocket.svg";
    /// IA / sugerencias.
    SPARKLES = "ui/sparkles" => "icons/tabler/sparkles.svg";

    /// Explorador de archivos (activity bar). Lucide.
    FILE_TREE = "ui/folder-tree" => "icons/lucide/folder-tree.svg";
    /// Plegar todo. Lucide.
    COLLAPSE_ALL = "ui/chevrons-down-up" => "icons/lucide/chevrons-down-up.svg";
    /// Archivo genérico. Lucide.
    FILE = "ui/file" => "icons/lucide/file.svg";
    /// Código fuente. Lucide.
    FILE_CODE = "ui/file-code" => "icons/lucide/file-code.svg";
    /// Texto y documentación. Lucide.
    FILE_TEXT = "ui/file-text" => "icons/lucide/file-text.svg";
    /// JSON, TOML, YAML. Lucide.
    FILE_BRACES = "ui/file-braces" => "icons/lucide/file-braces.svg";
    /// Imagen. Lucide.
    FILE_IMAGE = "ui/file-image" => "icons/lucide/file-image.svg";
    /// Lockfile o secreto. Lucide.
    FILE_LOCK = "ui/file-lock" => "icons/lucide/file-lock.svg";
    /// Script de shell. Lucide.
    FILE_TERMINAL = "ui/file-terminal" => "icons/lucide/file-terminal.svg";
    /// Configuración. Lucide.
    FILE_COG = "ui/file-cog" => "icons/lucide/file-cog.svg";
    /// Archivo comprimido. Lucide.
    FILE_ARCHIVE = "ui/file-archive" => "icons/lucide/file-archive.svg";
    /// Docker y contenedores. Lucide.
    CONTAINER = "ui/container" => "icons/lucide/container.svg";
    /// Manifiesto de paquete. Lucide.
    PACKAGE = "ui/package" => "icons/lucide/package.svg";
    /// Git: rama (sección Git del dock). Lucide.
    GIT_BRANCH = "ui/git-branch" => "icons/lucide/git-branch.svg";
    /// Git: commit. Lucide.
    GIT_COMMIT = "ui/git-commit-horizontal" => "icons/lucide/git-commit-horizontal.svg";
    /// Git: conflicto de fusión. Lucide.
    GIT_CONFLICT = "ui/git-merge-conflict" => "icons/lucide/git-merge-conflict.svg";
    /// Ver un diff. Lucide.
    FILE_DIFF = "ui/file-diff" => "icons/lucide/file-diff.svg";
    /// Deshacer / descartar cambios. Lucide.
    UNDO = "ui/undo-2" => "icons/lucide/undo-2.svg";
    /// Git: sincronizar con el remoto. Lucide.
    GIT_SYNC = "ui/refresh-cw" => "icons/lucide/refresh-cw.svg";
    /// Git: crear rama. Lucide.
    GIT_BRANCH_PLUS = "ui/git-branch-plus" => "icons/lucide/git-branch-plus.svg";
    /// Stack de Docker Compose.
    STACK = "ui/stack" => "icons/tabler/stack-2.svg";
    /// Eliminar.
    TRASH = "ui/trash" => "icons/tabler/trash.svg";
    /// Levantar (Compose up).
    ARROW_BAR_UP = "ui/arrow-bar-to-up" => "icons/tabler/arrow-bar-to-up.svg";
    /// Bajar (Compose down).
    ARROW_BAR_DOWN = "ui/arrow-bar-to-down" => "icons/tabler/arrow-bar-to-down.svg";
    /// Puertos en escucha.
    PLUG_CONNECTED = "ui/plug-connected" => "icons/tabler/plug-connected.svg";
    /// Host SSH.
    SERVER = "ui/server" => "icons/tabler/server.svg";
    /// Contraseña o passphrase.
    KEY = "ui/key" => "icons/tabler/key.svg";

    /// PowerShell (Tabler outline, tintado por token).
    BRAND_POWERSHELL = "brand/powershell" => "icons/tabler/brand-powershell.svg";
    /// Rust.
    BRAND_RUST = "brand/rust" => "icons/simple/rust.svg";
    /// OpenCode.
    BRAND_OPENCODE = "brand/opencode" => "icons/simple/opencode.svg";
    /// GitHub Copilot.
    BRAND_COPILOT = "brand/copilot" => "icons/simple/githubcopilot.svg";
    /// Claude (Claude Code).
    BRAND_CLAUDE = "brand/claude" => "icons/simple/claude.svg";
    /// Anthropic.
    BRAND_ANTHROPIC = "brand/anthropic" => "icons/simple/anthropic.svg";
    /// Google Gemini (Gemini CLI).
    BRAND_GEMINI = "brand/gemini" => "icons/simple/googlegemini.svg";
    /// OpenAI (Codex).
    BRAND_OPENAI = "brand/openai" => "icons/simple/openai.svg";
    /// Google Antigravity (`agy`): no está en simple-icons; viene de LobeHub.
    BRAND_ANTIGRAVITY = "brand/antigravity" => "icons/lobehub/antigravity.svg";
    /// Git (Git Bash).
    BRAND_GIT = "brand/git" => "icons/simple/git.svg";
    /// Ubuntu.
    BRAND_UBUNTU = "brand/ubuntu" => "icons/simple/ubuntu.svg";
    /// Debian.
    BRAND_DEBIAN = "brand/debian" => "icons/simple/debian.svg";
    /// Linux (Tux), para distros WSL sin marca propia.
    BRAND_LINUX = "brand/linux" => "icons/simple/linux.svg";
    /// fish shell.
    BRAND_FISH = "brand/fish" => "icons/simple/fishshell.svg";
    /// GNU Bash.
    BRAND_BASH = "brand/bash" => "icons/simple/gnubash.svg";
    /// Nushell.
    BRAND_NUSHELL = "brand/nushell" => "icons/simple/nushell.svg";
    /// Zsh.
    BRAND_ZSH = "brand/zsh" => "icons/simple/zsh.svg";
}

/// Busca un icono por id estable.
pub fn entry(id: &str) -> Option<&'static IconEntry> {
    REGISTRY.iter().find(|entry| entry.id == id)
}

/// Ruta de asset de un id estable (`by_id("brand/claude")`).
pub fn by_id(id: &str) -> Option<&'static str> {
    entry(id).map(|entry| entry.path)
}

/// Id estable de una ruta de asset (inverso de [`by_id`]; el primero gana si
/// dos ids comparten SVG).
pub fn id_of(path: &str) -> Option<&'static str> {
    REGISTRY
        .iter()
        .find(|entry| entry.path == path)
        .map(|entry| entry.id)
}

/// Rutas de todos los iconos, sin duplicados.
pub fn all_paths() -> impl Iterator<Item = &'static str> {
    REGISTRY
        .iter()
        .enumerate()
        .filter(|(index, entry)| {
            !REGISTRY[..*index]
                .iter()
                .any(|earlier| earlier.path == entry.path)
        })
        .map(|(_, entry)| entry.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_namespaced() {
        let mut ids = std::collections::HashSet::new();
        for entry in REGISTRY {
            assert!(ids.insert(entry.id), "id duplicado: {}", entry.id);
            assert!(
                ["ui/", "brand/", "app/"]
                    .iter()
                    .any(|prefix| entry.id.starts_with(prefix)),
                "id sin espacio de nombres: {}",
                entry.id
            );
        }
    }

    #[test]
    fn every_icon_is_a_non_empty_svg() {
        for entry in REGISTRY {
            let text = std::str::from_utf8(entry.bytes).expect("SVG en UTF-8");
            assert!(text.contains("<svg"), "{} no es SVG", entry.path);
        }
    }

    #[test]
    fn lookup_by_id_and_path_round_trips() {
        assert_eq!(by_id("brand/claude"), Some(BRAND_CLAUDE));
        assert_eq!(by_id("ui/x"), Some(CLOSE));
        assert_eq!(by_id("brand/no-existe"), None);
        assert_eq!(id_of(BRAND_GEMINI), Some("brand/gemini"));
        assert_eq!(id_of(ROCKET), Some("ui/rocket"));
    }

    #[test]
    fn agents_and_shells_have_icons() {
        for id in [
            "brand/claude",
            "brand/gemini",
            "brand/openai",
            "brand/antigravity",
            "brand/opencode",
            "brand/copilot",
            "brand/powershell",
            "brand/git",
            "brand/ubuntu",
            "brand/debian",
            "brand/linux",
            "brand/fish",
            "brand/bash",
            "ui/robot",
        ] {
            assert!(by_id(id).is_some(), "falta {id}");
        }
    }

    #[test]
    fn all_paths_has_no_duplicates() {
        let paths: Vec<_> = all_paths().collect();
        let unique: std::collections::HashSet<_> = paths.iter().collect();
        assert_eq!(paths.len(), unique.len());
        assert!(paths.contains(&BRAND_ANTIGRAVITY));
    }
}
