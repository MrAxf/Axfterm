//! Plantilla comentada de `config.toml` que se escribe una sola vez en el
//! primer arranque, con los perfiles descubiertos.

use crate::profiles::{Discovery, Profile};
use serde::Serialize;

/// Cuerpo fijo de la plantilla. `__DEFAULT_PROFILE__` se sustituye.
const TEMPLATE_BODY: &str = r#"# Axfterm — configuración de usuario.
#
# Este archivo es la interfaz de configuración: se recarga en caliente al
# guardar. Un campo desconocido o fuera de rango es un error visible y se
# conserva la última configuración válida.
schema_version = 1

[ui]
# Tema por nombre: built-in (One Dark, Monokai, Cobalt2) o un archivo de themes/.
theme = "One Dark"
# Fuente de la interfaz; sin valor se usa la recomendada de la plataforma.
# font_family = "Segoe UI"
# Tamaño base en píxeles lógicos (11–24). Todo tamaño de la UI se deriva de él.
font_size = 14.0
# Escala global de la UI (0.8–2.0). El DPI del monitor se aplica aparte.
scale = 1.0

[terminal]
# Perfil de las pestañas nuevas. Debe existir en [[profiles]].
default_profile = "__DEFAULT_PROFILE__"
# Fuente monoespaciada, independiente de la UI.
# font_family = "Cascadia Mono"
# Tamaño de celda en píxeles (8–32).
font_size = 13.0
# Ligaduras de la fuente (=> != ->) si la fuente las trae.
font_ligatures = true
# Features OpenType extra: "ss01" activa, "cv05=2" elige variante, "-calt" apaga.
# font_features = ["ss01", "zero"]
# Multiplicador de altura de línea (1.0–2.5).
line_height = 1.0
# Líneas de historial por terminal (0–50000).
scrollback_lines = 10000
# Cursor: block | bar | underline.
cursor_style = "block"
cursor_blink = true
# Guardar el historial al cerrar y restaurarlo (con el texto sin enviar) al reabrir.
restore_history = true
# Imágenes en línea con kitty graphics y Sixel (yazi, chafa, icat...).
inline_images = true
# Memoria máxima de imágenes por terminal, en MiB (16–1024).
image_memory_mb = 128
# Rutas clicables (src/main.rs:42:7, C:\x\y.txt…) además de URLs.
link_paths = true
# Exigir Ctrl para resaltar y abrir enlaces con el ratón. Ctrl+Mayús+clic
# revela la ruta en el explorador; Ctrl+Shift+L etiqueta los enlaces visibles.
link_require_ctrl = true

[agents]
# Detección local de agentes de IA (sin red).
enabled = true
# Intervalo del escaneo de procesos en milisegundos (500–5000).
scan_interval_ms = 1500
# Avisar cuando un agente espera una respuesta.
notify_on_attention = true
# Cuota de la suscripción en los botones de agente, si el CLI la guarda en
# disco (hoy, Codex). Nunca se consulta la red.
show_quota = true
# Reabrir al arrancar los agentes que estaban abiertos, en su misma sesión.
resume_on_restore = true
# TUIs de agente a pantalla completa, con su propio scroll (Claude Code). Una
# variable que ya tengas en tu entorno manda sobre esta opción.
fullscreen_tui = true

# Agentes propios, además de los integrados:
# [[agents.custom]]
# id = "aider"
# label = "Aider"
# binaries = ["aider", "aider.exe"]
# script_markers = []
# icon = "tabler/robot"
# command = "aider --model sonnet"
# resume_args = ["--restore-chat-history"]
# resume_session_args = ["--resume", "{id}"]

[files]
# Explorador de archivos del panel derecho.
show_hidden = false
# Ocultar lo que ignora .gitignore (proyectos locales).
respect_gitignore = true
# Reglas integradas para abrir Dockerfile, docker-compose, Cargo.toml,
# package.json, Makefile, scripts… Las reglas propias tienen prioridad.
builtin_rules = true
# Nombres que nunca se muestran:
# exclude = ["*.log", "node_modules"]

# Editor para las rutas clicables de la terminal; sin él se abren con la
# aplicación del sistema. Marcadores: {path} {line} {column}.
# editor = "code -g {path}:{line}:{column}"

# Reglas propias de apertura. El comando se escribe en una terminal nueva del
# proyecto; marcadores citados para su shell: {path} {rel} {dir} {name}
# {stem} {root}, y {line} {column} (vacíos si no hay posición). `cwd` = "root" (por defecto) o "file_dir".
# [[files.rules]]
# id = "compose-prod"
# name = "Docker Compose (prod)"
# match = ["docker-compose.prod.yml"]
#
# [[files.rules.actions]]
# label = "Levantar"
# command = "docker compose -f {path} up -d"
# default = true

[containers]
# Contenedores del panel derecho. El CLI se ejecuta en local o, en proyectos
# WSL, dentro de la distro. Nunca se consulta la red.
enabled = true
# Ejecutable compatible con Docker: "docker", "podman" o una ruta.
cli = "docker"
# Relectura mientras la sección está a la vista (1000–60000 ms).
refresh_ms = 3000
show_stopped = true
# Líneas previas que muestra «Ver logs».
logs_tail = 500

[ports]
# Puertos TCP en escucha del panel derecho: se leen de la tabla de sockets
# del sistema, sin red. Pertenecen a un proyecto si su proceso cuelga de una
# de sus terminales o trabaja en su carpeta.
enabled = true
# Relectura mientras la sección está a la vista (1000–60000 ms).
refresh_ms = 3000
# Mostrar también los puertos de procesos del sistema en «todos».
show_system = false

[control]
# Permite manejar Axfterm desde sus propias terminales con el CLI `axf`: lo
# usan los agentes de IA con la skill «axfterm». Canal local, solo para tu
# usuario y con un token por terminal. Se aplica al reiniciar Axfterm.
enabled = true

[git]
# Panel Git del dock, decoraciones del explorador y rama en la sidebar. git
# se ejecuta en local o, en proyectos WSL, dentro de la distro. Las consultas
# de fondo nunca usan la red salvo «Sincronizar» (fetch, pull y push sin
# pedir credenciales); push, pull y fetch sueltos se abren en una pestaña.
enabled = true
# Ejecutable: "git" o una ruta sin espacios.
binary = "git"
# Paginador de los diffs en pestaña, p. ej. "delta"; vacío, sin paginador.
pager = ""
explorer_decorations = true
sidebar_branch = true
# Commit guiado paso a paso según Conventional Commits 1.0.0; false, mensaje libre.
conventional_commits = true
# Sondeo sin watcher (WSL) o de respaldo (1000–60000 ms).
refresh_ms = 2000

[ssh]
# Los perfiles SSH se crean con el asistente «Nuevo perfil SSH…» y se guardan
# en [[profiles]] con una tabla [profiles.ssh] (host, user, port, identity).
# Axfterm solo lanza `ssh` y pide la contraseña o la passphrase en un modal,
# sin guardarla nunca.
# Ejecutable de OpenSSH: "ssh" del PATH o una ruta.
binary = "ssh"
# Hosts de ~/.ssh/config que no se ofrecen al importar (los que solo sirven a git).
exclude = ["github.com", "gitlab.com", "bitbucket.org", "ssh.dev.azure.com"]

[keymap]
# Atajos por acción: `"accion" = "atajo"` o una lista de atajos.
# "tab.new" = "ctrl-shift-t"
# "pane.split-right" = ["ctrl-shift-d", "ctrl-alt-right"]
# Quita los atajos por defecto de una acción:
# unbind = ["app.quit"]

# Perfiles de terminal en orden de menú. `command` es una línea con el
# ejecutable y sus argumentos: sin shell, sin variables y sin operadores.
# `icon` es un id de catálogo (brand/git, tabler/terminal-2) o una imagen.
# `[profiles.agent_commands]` cambia el comando de un agente en ese perfil:
# opencode = "opencode2"
"#;

/// Plantilla completa con los perfiles descubiertos y el perfil por defecto
/// preferido (`pwsh` > `powershell` > `git-bash` > el primero).
pub fn default_template(discovery: &Discovery) -> String {
    let default_profile = discovery.default_profile();
    let mut text = TEMPLATE_BODY.replace("__DEFAULT_PROFILE__", default_profile.as_str());

    #[derive(Serialize)]
    struct Profiles<'a> {
        profiles: &'a [Profile],
    }
    let profiles = discovery.profiles_only();
    match toml::to_string(&Profiles {
        profiles: &profiles,
    }) {
        Ok(body) => text.push_str(&body),
        Err(error) => {
            tracing::error!("no se pudieron serializar los perfiles de la plantilla: {error}");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{DetectedProfile, Profile};
    use crate::schema::{CONFIG_SCHEMA_VERSION, parse_str};

    fn discovery(profiles: &[Profile]) -> Discovery {
        Discovery {
            profiles: profiles
                .iter()
                .cloned()
                .map(|profile| DetectedProfile {
                    profile,
                    executable: None,
                })
                .collect(),
        }
    }

    #[test]
    fn template_parses_and_uses_the_preferred_default() {
        let discovery = discovery(&[
            Profile::new("cmd", "Símbolo del sistema", r"C:\Windows\System32\cmd.exe"),
            Profile::new(
                "git-bash",
                "Git Bash",
                r#""C:\Program Files\Git\bin\bash.exe" --login -i"#,
            )
            .with_icon("brand/git"),
            Profile::new("wsl-ubuntu", "Ubuntu (WSL)", "wsl.exe -d Ubuntu")
                .with_icon("brand/ubuntu"),
        ]);
        let template = default_template(&discovery);
        let config = parse_str(&template, "plantilla").expect("plantilla válida");
        assert_eq!(config.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(config.terminal.default_profile.as_str(), "git-bash");
        assert_eq!(config.profiles, discovery.profiles_only());
        assert!(template.contains("# Perfiles de terminal"));
        assert!(template.contains("[[agents.custom]]"));
    }

    #[test]
    fn template_with_real_discovery_is_valid() {
        let discovery =
            crate::profiles::discover_with(crate::profiles::Platform::current(), &NoWsl);
        parse_str(&default_template(&discovery), "plantilla").expect("plantilla válida");
    }

    struct NoWsl;

    impl crate::profiles::DiscoveryHost for NoWsl {
        fn var(&self, name: &str) -> Option<std::ffi::OsString> {
            std::env::var_os(name)
        }

        fn is_file(&self, path: &std::path::Path) -> bool {
            path.is_file()
        }

        fn git_install_path(&self) -> Option<std::path::PathBuf> {
            None
        }

        fn wsl_distros(&self) -> Result<Vec<String>, String> {
            Err("omitido".into())
        }
    }
}
