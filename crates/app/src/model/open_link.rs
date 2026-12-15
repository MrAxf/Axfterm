//! Enlaces de la terminal (`TerminalViewEvent::OpenLink`): URLs al
//! navegador; rutas al editor de `[files] editor` o a la aplicación del
//! sistema; carpetas, ejecutables y `Ctrl+Mayús+clic` al explorador.
//!
//! Un clic nunca ejecuta nada: los binarios se revelan siempre y los scripts
//! también, salvo que haya editor (editarlos no los ejecuta). Las reglas de
//! `[files]` no se usan aquí porque varias lanzan comandos.

use std::path::Path;

use axf_core::{ExecutableKind, executable_kind};
use axf_files::{Position, ProjectLocation, expand_editor};
use axf_term_view::{LinkContext, LinkSettings, LinkTarget, OpenLink};
use axf_ui::gpui::Context;
use axf_workspace::{ProjectHost, ProjectId, TerminalId};

use super::{AppModel, ModelEvent, TerminalSlot};

/// Qué hace la app con una ruta clicada.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PathAction {
    Reveal,
    Editor(String),
    System,
}

/// Decide qué hacer con una ruta (puro).
fn path_action(path: &Path, is_dir: bool, reveal: bool, editor: Option<&str>) -> PathAction {
    if reveal || is_dir {
        return PathAction::Reveal;
    }
    match (executable_kind(path), editor) {
        (Some(ExecutableKind::Binary), _) | (Some(ExecutableKind::Script), None) => {
            PathAction::Reveal
        }
        (_, Some(editor)) => PathAction::Editor(editor.to_owned()),
        (None, None) => PathAction::System,
    }
}

impl AppModel {
    /// Comportamiento de los enlaces según la config.
    pub(super) fn link_settings(&self) -> LinkSettings {
        LinkSettings {
            paths: self.config.terminal.link_paths,
            require_ctrl: self.config.terminal.link_require_ctrl,
            editor: self.config.files.editor.is_some(),
        }
    }

    /// Raíz y distro contra las que una terminal del proyecto resuelve rutas.
    pub(super) fn link_context(&self, project: ProjectId) -> LinkContext {
        let Some(project) = self.workspace.project(project) else {
            return LinkContext::default();
        };
        match &project.host {
            ProjectHost::Local => LinkContext {
                root: Some(project.root.clone()),
                wsl_distro: None,
            },
            ProjectHost::Wsl { distro } => LinkContext {
                root: Some(project.root.clone()),
                wsl_distro: Some(distro.clone()),
            },
            // Las rutas remotas no se abren aquí; las URLs sí.
            ProjectHost::Ssh { .. } => LinkContext::default(),
        }
    }

    /// Lleva la config de enlaces a las terminales abiertas.
    pub(super) fn apply_link_settings(&mut self, cx: &mut Context<'_, Self>) {
        let settings = self.link_settings();
        for slot in self.terminals.values() {
            if let TerminalSlot::Live { view, .. } = slot {
                view.update(cx, |view, cx| view.set_link_settings(settings, cx));
            }
        }
    }

    /// Abre un enlace que pidió la terminal `terminal`.
    pub(super) fn open_link(
        &mut self,
        terminal: TerminalId,
        link: &OpenLink,
        cx: &mut Context<'_, Self>,
    ) {
        match &link.target {
            LinkTarget::Url(url) => cx.open_url(url),
            LinkTarget::Path {
                path,
                line,
                column,
                is_dir,
            } => {
                let editor = self.config.files.editor.as_deref();
                match path_action(path, *is_dir, link.reveal, editor) {
                    PathAction::Reveal => self.reveal_link(terminal, path, cx),
                    PathAction::System => cx.open_with_system(path),
                    PathAction::Editor(template) => {
                        let position = Position {
                            line: *line,
                            column: *column,
                        };
                        self.launch_editor(&template, path, position, cx);
                    }
                }
            }
        }
    }

    /// Revela la ruta en el explorador del panel derecho si es del proyecto
    /// de la terminal; si no, en el del sistema.
    fn reveal_link(&mut self, terminal: TerminalId, path: &Path, cx: &mut Context<'_, Self>) {
        let project = self
            .workspace
            .tab_for_terminal(terminal)
            .and_then(|tab| self.workspace.tab(tab))
            .map(|tab| tab.project_id);
        let inside = project.and_then(|project| {
            let location = self.project_location(project)?;
            Some((project, project_rel(&location, path)?))
        });
        match inside {
            Some(reveal) => {
                self.pending_reveal = Some(reveal);
                cx.emit(ModelEvent::RevealPending);
            }
            None => cx.reveal_path(path),
        }
    }

    /// Ruta pendiente de revelar en el explorador (la retira la ventana).
    pub(crate) fn take_pending_reveal(&mut self) -> Option<(ProjectId, String)> {
        self.pending_reveal.take()
    }

    /// Lanza el editor configurado sin ventana de consola, fuera del hilo de
    /// UI; un fallo se avisa.
    fn launch_editor(
        &mut self,
        template: &str,
        path: &Path,
        position: Position,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(line) = expand_editor(template, path, position) else {
            self.notify_warning("La ruta no se puede pasar al editor", cx);
            return;
        };
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_editor(&line) })
                .await;
            if let Err(error) = result {
                this.update(cx, |model, cx| {
                    model.notify_warning(
                        format!("No se pudo abrir {} en el editor: {error}", path.display()),
                        cx,
                    );
                })
                .ok();
            }
        })
        .detach();
    }
}

/// Ruta relativa al proyecto de una ruta nativa, si está dentro.
fn project_rel(location: &ProjectLocation, path: &Path) -> Option<String> {
    match location {
        ProjectLocation::Local(_) => location.relative(path),
        ProjectLocation::Wsl { .. } => {
            let root = location.native_path("");
            let root = root.to_string_lossy().to_lowercase();
            let text = path.to_string_lossy();
            if !text.to_lowercase().starts_with(&root) {
                return None;
            }
            let rest = text.get(root.len()..)?;
            if !(rest.is_empty() || rest.starts_with('\\')) {
                return None;
            }
            Some(
                rest.split('\\')
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("/"),
            )
        }
    }
}

/// Ejecuta la línea del editor con la shell del sistema y espera a que el
/// lanzador termine (los editores de escritorio vuelven enseguida).
fn run_editor(line: &str) -> Result<(), String> {
    let mut command = shell_command(line);
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.lines().find(|line| !line.trim().is_empty());
    Err(message.map_or_else(
        || format!("terminó con {}", output.status),
        |message| message.trim().to_owned(),
    ))
}

#[cfg(windows)]
fn shell_command(line: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("cmd");
    // `/S /C "…"`: cmd quita solo las comillas exteriores y respeta las de la
    // ruta citada.
    command
        .raw_arg(format!("/D /S /C \"{line}\""))
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn shell_command(line: &str) -> std::process::Command {
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(line)
        .stdin(std::process::Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_never_execute() {
        let editor = Some("code -g {path}:{line}");
        assert_eq!(
            path_action(Path::new("a.rs"), false, false, None),
            PathAction::System
        );
        assert_eq!(
            path_action(Path::new("a.rs"), false, false, editor),
            PathAction::Editor("code -g {path}:{line}".into())
        );
        assert_eq!(
            path_action(Path::new("a.rs"), false, true, editor),
            PathAction::Reveal
        );
        assert_eq!(
            path_action(Path::new("src"), true, false, editor),
            PathAction::Reveal
        );
        assert_eq!(
            path_action(Path::new("setup.exe"), false, false, editor),
            PathAction::Reveal
        );
        assert_eq!(
            path_action(Path::new("build.ps1"), false, false, None),
            PathAction::Reveal
        );
        assert!(matches!(
            path_action(Path::new("build.ps1"), false, false, editor),
            PathAction::Editor(_)
        ));
    }

    #[cfg(windows)]
    #[test]
    fn wsl_paths_are_relative_to_the_unc_root() {
        let location = ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/u/app".into(),
        };
        assert_eq!(
            project_rel(
                &location,
                Path::new(r"\\wsl.localhost\Ubuntu\home\u\app\src\x.rs")
            )
            .as_deref(),
            Some("src/x.rs")
        );
        assert_eq!(
            project_rel(&location, Path::new(r"\\wsl.localhost\Ubuntu\home\u\apple")),
            None
        );
    }
}
