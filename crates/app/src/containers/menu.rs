//! Menú de una fila de contenedores: lo usan el clic derecho y Shift+F10 /
//! tecla Menú. Cada entrada es una [`RowAction`] sobre la fila.

use axf_containers::ContainerState;
use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{Context, DismissEvent, Focusable as _, WeakEntity, Window};
use axf_ui::icons;
use axf_workspace::ProjectId;

use super::{ContainersView, KeyboardMenu, RowAction, Target};
use crate::right_dock::parts;

/// Una entrada: `(etiqueta, atajo, icono, acción)`.
type Entry = (String, Option<&'static str>, &'static str, RowAction);

/// Entradas de una fila; `None` es un separador.
fn entries(target: &Target, project: Option<ProjectId>) -> Vec<Option<Entry>> {
    let item = |label: &str, keys, icon, action| Some((label.to_owned(), keys, icon, action));
    match target {
        Target::Stack(_) => vec![
            item(
                "Ver logs del stack",
                None,
                icons::FILE_TEXT,
                RowAction::Logs,
            ),
            item(
                "Reiniciar el stack",
                None,
                icons::RESTART,
                RowAction::StackRestart,
            ),
            item("Detener el stack", None, icons::STOP, RowAction::StackStop),
            None,
            item("Bajar el stack…", None, icons::TRASH, RowAction::StackDown),
        ],
        Target::Container { container, owner } => {
            let running = container.state == ContainerState::Running;
            let mut list = vec![item(
                "Ver logs",
                Some("Enter"),
                icons::FILE_TEXT,
                RowAction::Logs,
            )];
            if running {
                list.push(item(
                    "Abrir shell",
                    Some("Ctrl+Enter"),
                    icons::TERMINAL,
                    RowAction::Shell,
                ));
            }
            let (start_stop, icon) = if container.state.is_active() {
                ("Detener", icons::STOP)
            } else {
                ("Arrancar", icons::PLAYER_PLAY)
            };
            list.push(item(
                start_stop,
                Some("Espacio"),
                icon,
                RowAction::StartStop,
            ));
            match container.state {
                ContainerState::Running => list.push(item(
                    "Pausar",
                    None,
                    icons::PLAYER_PAUSE,
                    RowAction::PauseResume,
                )),
                ContainerState::Paused => list.push(item(
                    "Reanudar",
                    None,
                    icons::PLAYER_PLAY,
                    RowAction::PauseResume,
                )),
                _ => {}
            }
            list.push(item(
                "Reiniciar",
                Some("Ctrl+R"),
                icons::RESTART,
                RowAction::Restart,
            ));
            let urls: Vec<String> = container
                .ports
                .iter()
                .filter_map(|port| port.url())
                .collect();
            if !urls.is_empty() {
                list.push(None);
                for (index, url) in urls.into_iter().enumerate() {
                    let keys = (index == 0).then_some("Ctrl+O");
                    list.push(item(
                        &format!("Abrir {url}"),
                        keys,
                        icons::EXTERNAL_LINK,
                        RowAction::OpenPort(Some(url)),
                    ));
                }
            }
            list.push(None);
            list.push(item(
                "Copiar ID",
                Some("Ctrl+C"),
                icons::DUPLICATE,
                RowAction::CopyId,
            ));
            list.push(item(
                "Inspeccionar",
                None,
                icons::SEARCH,
                RowAction::Inspect,
            ));
            if project.is_some() && *owner != project {
                list.push(item(
                    "Asignar a este proyecto",
                    None,
                    icons::FOLDER,
                    RowAction::Assign,
                ));
            }
            list.push(None);
            list.push(item(
                "Eliminar…",
                Some("Supr"),
                icons::TRASH,
                RowAction::Remove,
            ));
            list
        }
    }
}

/// Rellena `menu` con las entradas de `target`.
pub(super) fn build(
    menu: PopupMenu,
    view: WeakEntity<ContainersView>,
    target: Target,
    project: Option<ProjectId>,
) -> PopupMenu {
    let mut menu = menu;
    for entry in entries(&target, project) {
        let Some((label, keys, icon, action)) = entry else {
            menu = menu.separator();
            continue;
        };
        let view = view.clone();
        let target = target.clone();
        menu = menu.entry(MenuEntry::new(label).icon(icon).keys_opt(keys).on_click(
            move |_, window, cx| {
                view.update(cx, |view, cx| {
                    view.run(target.clone(), action.clone(), window, cx)
                })
                .ok();
            },
        ));
    }
    menu
}

impl ContainersView {
    /// Abre el menú de la fila seleccionada junto a ella (Shift+F10 / Menú).
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        let Some(target) = self.target(&row) else {
            return;
        };
        let Some(position) = parts::row_anchor(&self.scroll, index, cx) else {
            return;
        };
        let weak = cx.entity().downgrade();
        let project = self.project;
        let view = PopupMenu::build(window, cx, |menu, _, _| {
            build(menu, weak.clone(), target.clone(), project)
        });
        let subscription =
            cx.subscribe_in(&view, window, |this, _, _: &DismissEvent, window, cx| {
                this.menu = None;
                window.focus(&this.focus, cx);
                cx.notify();
            });
        window.focus(&view.focus_handle(cx), cx);
        self.menu = Some(KeyboardMenu {
            view,
            position,
            _subscription: subscription,
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_containers::{Container, PortBinding};

    fn container(state: ContainerState) -> Container {
        Container {
            id: "id".into(),
            name: "web".into(),
            image: "img".into(),
            state,
            exit_code: None,
            health: None,
            created: None,
            ports: vec![PortBinding {
                host_port: 8080,
                container_port: 80,
                protocol: "tcp".into(),
                host_ip: "0.0.0.0".into(),
            }],
            binds: Vec::new(),
            compose: None,
        }
    }

    fn labels(target: &Target, project: Option<ProjectId>) -> Vec<String> {
        entries(target, project)
            .into_iter()
            .flatten()
            .map(|(label, ..)| label)
            .collect()
    }

    #[test]
    fn running_container_offers_shell_ports_and_pause() {
        let project = ProjectId::new(1);
        let target = Target::Container {
            container: Box::new(container(ContainerState::Running)),
            owner: Some(project),
        };
        let labels = labels(&target, Some(project));
        assert!(labels.iter().any(|label| label.starts_with("Abrir shell")));
        assert!(labels.iter().any(|label| label.starts_with("Detener")));
        assert!(labels.iter().any(|label| label == "Pausar"));
        assert!(
            labels
                .iter()
                .any(|label| label.contains("http://localhost:8080"))
        );
        assert!(!labels.iter().any(|label| label.starts_with("Asignar")));
    }

    #[test]
    fn stopped_foreign_container_can_be_started_and_assigned() {
        let target = Target::Container {
            container: Box::new(container(ContainerState::Exited)),
            owner: None,
        };
        let labels = labels(&target, Some(ProjectId::new(1)));
        assert!(labels.iter().any(|label| label.starts_with("Arrancar")));
        assert!(!labels.iter().any(|label| label.starts_with("Abrir shell")));
        assert!(labels.iter().any(|label| label.starts_with("Asignar")));
    }
}
