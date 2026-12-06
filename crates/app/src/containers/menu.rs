//! Menú de una fila de contenedores: lo usan el clic derecho y Shift+F10 /
//! tecla Menú. Cada entrada es una [`RowAction`] sobre la fila.

use axf_containers::ContainerState;
use axf_ui::gpui::component::menu::{PopupMenu, PopupMenuItem};
use axf_ui::gpui::{
    App, Context, DismissEvent, Focusable as _, Pixels, Point, WeakEntity, Window, point,
};
use axf_ui::theme;
use axf_workspace::ProjectId;

use super::{ContainersView, KeyboardMenu, RowAction, Target};

/// `(etiqueta, acción)` de una fila.
fn entries(target: &Target, project: Option<ProjectId>) -> Vec<Option<(String, RowAction)>> {
    let item = |label: &str, action| Some((label.to_owned(), action));
    match target {
        Target::Stack(_) => vec![
            item("Ver logs del stack", RowAction::Logs),
            item("Reiniciar el stack", RowAction::StackRestart),
            item("Detener el stack", RowAction::StackStop),
            None,
            item("Bajar el stack…", RowAction::StackDown),
        ],
        Target::Container { container, owner } => {
            let running = container.state == ContainerState::Running;
            let mut list = vec![item("Ver logs  (Enter)", RowAction::Logs)];
            if running {
                list.push(item("Abrir shell  (Ctrl+Enter)", RowAction::Shell));
            }
            let start_stop = if container.state.is_active() {
                "Detener  (Espacio)"
            } else {
                "Arrancar  (Espacio)"
            };
            list.push(item(start_stop, RowAction::StartStop));
            match container.state {
                ContainerState::Running => list.push(item("Pausar", RowAction::PauseResume)),
                ContainerState::Paused => list.push(item("Reanudar", RowAction::PauseResume)),
                _ => {}
            }
            list.push(item("Reiniciar  (Ctrl+R)", RowAction::Restart));
            let urls: Vec<String> = container
                .ports
                .iter()
                .filter_map(|port| port.url())
                .collect();
            if !urls.is_empty() {
                list.push(None);
                for (index, url) in urls.into_iter().enumerate() {
                    let shortcut = if index == 0 { "  (Ctrl+O)" } else { "" };
                    list.push(item(
                        &format!("Abrir {url}{shortcut}"),
                        RowAction::OpenPort(Some(url)),
                    ));
                }
            }
            list.push(None);
            list.push(item("Copiar ID  (Ctrl+C)", RowAction::CopyId));
            list.push(item("Inspeccionar", RowAction::Inspect));
            if project.is_some() && *owner != project {
                list.push(item("Asignar a este proyecto", RowAction::Assign));
            }
            list.push(None);
            list.push(item("Eliminar…  (Supr)", RowAction::Remove));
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
        let Some((label, action)) = entry else {
            menu = menu.separator();
            continue;
        };
        let view = view.clone();
        let target = target.clone();
        menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| {
                view.run(target.clone(), action.clone(), window, cx)
            })
            .ok();
        }));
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
        let depth = match row {
            axf_containers::tree::Row::Container { depth, .. } => depth,
            axf_containers::tree::Row::Stack { .. } => 0,
        };
        let position = self.row_position(index, depth, cx);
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

    /// Esquina inferior izquierda de una fila en coordenadas de ventana.
    fn row_position(&self, index: usize, depth: usize, cx: &App) -> Point<Pixels> {
        let metrics = theme::metrics(cx);
        let state = self.scroll.0.borrow();
        let bounds = state.base_handle.bounds();
        let offset = state.base_handle.offset();
        let indent = metrics.list_indent() * (depth as f32 + 1.0);
        let y = bounds.origin.y + offset.y + metrics.row_height() * (index as f32 + 1.0);
        let y = y.clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
        point(bounds.origin.x + indent, y)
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
            .map(|(label, _)| label)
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
