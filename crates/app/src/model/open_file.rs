//! Archivos del explorador: abrirlos con un comando de su regla en una
//! pestaña nueva, con la aplicación del sistema, insertar sus rutas en la
//! terminal enfocada y copiarlas.

use std::path::PathBuf;

use axf_config::{ActionCwd, FileAction};
use axf_core::{DropPathStyle, format_dropped_paths};
use axf_files::{ListOptions, Position, ProjectLocation, RuleSet, expand, name_of, parent_rel};
use axf_ui::gpui::{App, ClipboardItem, Context, Window};
use axf_workspace::{ProjectHost, ProjectId, TabId};

use super::{AppModel, ModelEvent};

impl AppModel {
    /// Raíz del proyecto en forma de [`ProjectLocation`]. `None` en
    /// proyectos SSH: sus archivos no se leen desde aquí.
    pub(crate) fn project_location(&self, project: ProjectId) -> Option<ProjectLocation> {
        let project = self.workspace.project(project)?;
        Some(match &project.host {
            ProjectHost::Ssh { .. } => return None,
            ProjectHost::Local => ProjectLocation::Local(project.root.clone()),
            ProjectHost::Wsl { distro } => ProjectLocation::Wsl {
                distro: distro.clone(),
                root: project.root.to_string_lossy().replace('\\', "/"),
            },
        })
    }

    /// `true` si el proyecto vive en una máquina remota por SSH.
    pub(crate) fn is_ssh_project(&self, project: ProjectId) -> bool {
        self.workspace
            .project(project)
            .is_some_and(|project| project.host.ssh_profile().is_some())
    }

    /// Reglas de apertura activas (`[files]`).
    pub(crate) fn file_rules(&self) -> RuleSet {
        RuleSet::from_config(&self.config.files)
    }

    /// Qué muestra el explorador (`[files]`).
    pub(crate) fn list_options(&self) -> ListOptions {
        ListOptions::from_config(&self.config.files)
    }

    /// Doble clic / Enter sobre un archivo: la acción predeterminada de su
    /// regla o, sin regla, la aplicación del sistema.
    pub(crate) fn open_file(
        &mut self,
        project: ProjectId,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let action = self
            .file_rules()
            .find(rel)
            .and_then(|rule| rule.default_action())
            .cloned();
        match action {
            Some(action) => {
                self.run_file_action(project, rel, &action, window, cx);
            }
            None => self.open_with_system(project, rel, cx),
        }
    }

    /// Ejecuta `action` sobre el archivo `rel` en una pestaña nueva del
    /// proyecto: arranca el shell del perfil y escribe el comando expandido
    /// cuando el prompt está listo.
    pub(crate) fn run_file_action(
        &mut self,
        project: ProjectId,
        rel: &str,
        action: &FileAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let location = self.project_location(project)?;
        let cwd = match action.cwd {
            ActionCwd::Root => None,
            ActionCwd::FileDir => Some(shell_dir(&location, parent_rel(rel))),
        };
        let tab = self.new_tab_in(Some(project), None, None, cwd, window, cx)?;
        let tab_info = self.workspace.tab(tab)?.clone();
        let style = self
            .profile(&tab_info.profile_id)
            .and_then(|profile| profile.command_line().ok())
            .map(|line| DropPathStyle::for_program(&line.program))
            .unwrap_or_default();
        let Some(line) = expand(&action.command, &location, rel, style, Position::default()) else {
            self.notify_warning(
                format!("La ruta «{rel}» tiene caracteres que esta shell no admite."),
                cx,
            );
            return Some(tab);
        };
        self.workspace
            .set_tab_title(tab, format!("{} · {}", action.label, name_of(rel)));
        self.queue_launch_line(tab_info.terminal_id, line, cx);
        self.changed(cx);
        Some(tab)
    }

    /// Abre una terminal del proyecto en la carpeta relativa `rel`.
    pub(crate) fn new_terminal_in_dir(
        &mut self,
        project: ProjectId,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<TabId> {
        let location = self.project_location(project)?;
        let cwd = shell_dir(&location, rel);
        self.new_tab_in(Some(project), None, None, Some(cwd), window, cx)
    }

    /// Abre el archivo con la aplicación asociada del sistema.
    pub(crate) fn open_with_system(
        &mut self,
        project: ProjectId,
        rel: &str,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(location) = self.project_location(project) {
            cx.open_with_system(&location.native_path(rel));
        }
    }

    /// Muestra el archivo en el explorador del sistema.
    pub(crate) fn reveal_in_system(
        &mut self,
        project: ProjectId,
        rel: &str,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(location) = self.project_location(project) {
            cx.reveal_path(&location.native_path(rel));
        }
    }

    /// Pega las rutas citadas en la terminal enfocada (como al soltarlas) y
    /// le da el foco.
    pub(crate) fn insert_paths(
        &mut self,
        project: ProjectId,
        rels: &[String],
        cx: &mut Context<'_, Self>,
    ) {
        let Some(location) = self.project_location(project) else {
            return;
        };
        let Some(terminal) = self
            .workspace
            .focused()
            .tab
            .and_then(|tab| self.workspace.tab(tab))
            .map(|tab| tab.terminal_id)
        else {
            self.notify_info("No hay ninguna terminal enfocada", None, None, cx);
            return;
        };
        let Some(view) = self.terminal_view(terminal).cloned() else {
            return;
        };
        let paths: Vec<PathBuf> = rels.iter().map(|rel| location.native_path(rel)).collect();
        view.update(cx, |view, cx| {
            let style = view
                .program()
                .map(DropPathStyle::for_program)
                .unwrap_or_default();
            let text = format_dropped_paths(&paths, style);
            if !text.is_empty() {
                view.paste(&text, cx);
            }
        });
        cx.emit(ModelEvent::FocusTerminal(terminal));
    }

    /// Copia la ruta absoluta (o la relativa) al portapapeles, sin citar.
    pub(crate) fn copy_path(
        &mut self,
        project: ProjectId,
        rel: &str,
        relative: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(location) = self.project_location(project) else {
            return;
        };
        let text = if relative {
            match location {
                ProjectLocation::Local(_) if cfg!(windows) => rel.replace('/', "\\"),
                _ => rel.to_owned(),
            }
        } else {
            location.native_path(rel).to_string_lossy().into_owned()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// Proyecto y ruta relativa de la carpeta actual de la terminal enfocada,
    /// si está dentro de su proyecto.
    pub(crate) fn focused_terminal_dir(&self, cx: &App) -> Option<(ProjectId, String)> {
        let tab = self.workspace.tab(self.workspace.focused().tab?)?;
        let location = self.project_location(tab.project_id)?;
        let cwd = self
            .terminal_view(tab.terminal_id)
            .and_then(|view| view.read(cx).cwd().cloned())
            .or_else(|| tab.cwd.as_ref().map(PathBuf::from))?;
        Some((tab.project_id, location.relative(&cwd)?))
    }
}

/// Carpeta relativa como directorio de arranque de la shell: ruta local o
/// POSIX dentro de la distro.
fn shell_dir(location: &ProjectLocation, rel: &str) -> String {
    match location {
        ProjectLocation::Local(_) => location.native_path(rel).to_string_lossy().into_owned(),
        ProjectLocation::Wsl { root, .. } => {
            let root = root.trim_end_matches('/');
            if rel.is_empty() {
                root.to_owned()
            } else {
                format!("{root}/{rel}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_dir_is_posix_inside_wsl() {
        let location = ProjectLocation::Wsl {
            distro: "Ubuntu".into(),
            root: "/home/juan/app/".into(),
        };
        assert_eq!(shell_dir(&location, "api"), "/home/juan/app/api");
        assert_eq!(shell_dir(&location, ""), "/home/juan/app");
        let local = ProjectLocation::Local(PathBuf::from("proyecto"));
        assert_eq!(
            shell_dir(&local, "api"),
            PathBuf::from("proyecto").join("api").to_string_lossy()
        );
    }
}
