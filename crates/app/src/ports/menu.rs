//! Menú de una fila de puertos: lo usan el clic derecho y Shift+F10 / tecla
//! Menú. Cada entrada es una [`RowAction`] sobre la fila.

use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::component::menu::PopupMenu;
use axf_ui::gpui::{Context, DismissEvent, Focusable as _, WeakEntity, Window};
use axf_ui::icons;

use super::{KeyboardMenu, PortRow, PortsView, RowAction};
use crate::right_dock::parts;

/// Entrada del menú: `(etiqueta, atajo, icono, acción, activa)`; `None` es
/// un separador.
type Entry = Option<(String, Option<&'static str>, &'static str, RowAction, bool)>;

/// Entradas de una fila.
fn entries(row: &PortRow) -> Vec<Entry> {
    let item = |label: String, keys, icon, action| Some((label, keys, icon, action, true));
    let mut list = vec![
        item(
            format!("Abrir {}", row.entry.url("http")),
            Some("Enter"),
            icons::EXTERNAL_LINK,
            RowAction::Open,
        ),
        item(
            "Abrir con https".to_owned(),
            None,
            icons::EXTERNAL_LINK,
            RowAction::OpenHttps,
        ),
        None,
        item(
            "Copiar URL".to_owned(),
            Some("Ctrl+C"),
            icons::DUPLICATE,
            RowAction::CopyUrl,
        ),
    ];
    if row.entry.pid != 0 {
        list.push(item(
            "Copiar PID".to_owned(),
            None,
            icons::DUPLICATE,
            RowAction::CopyPid,
        ));
    }
    if row.container.is_some() {
        list.push(item(
            "Ver logs del contenedor".to_owned(),
            None,
            icons::FILE_TEXT,
            RowAction::Logs,
        ));
    }
    if row.owner.is_some_and(|owner| owner.tab.is_some()) {
        list.push(item(
            "Ir a la terminal".to_owned(),
            Some("Ctrl+T"),
            icons::TERMINAL,
            RowAction::GoToTerminal,
        ));
    }
    list.push(None);
    let (kill, keys) = match (&row.container, row.relay) {
        (Some(container), _) => (
            format!(
                "Publicado por {}: detenlo desde Contenedores",
                container.runtime
            ),
            None,
        ),
        (None, Some(relay)) => (
            format!("Reenviado por {relay}: ciérralo desde su origen"),
            None,
        ),
        (None, None) => (format!("Cerrar «{}»…", row.name), Some("Supr")),
    };
    list.push(Some((
        kill,
        keys,
        icons::CLOSE,
        RowAction::Kill,
        row.killable(),
    )));
    list
}

/// Rellena `menu` con las entradas de `row`.
pub(super) fn build(menu: PopupMenu, view: WeakEntity<PortsView>, row: PortRow) -> PopupMenu {
    let mut menu = menu;
    for entry in entries(&row) {
        let Some((label, keys, icon, action, enabled)) = entry else {
            menu = menu.separator();
            continue;
        };
        let view = view.clone();
        let row = row.clone();
        menu = menu.entry(
            MenuEntry::new(label)
                .icon(icon)
                .keys_opt(keys)
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    view.update(cx, |view, cx| view.run(row.clone(), action, window, cx))
                        .ok();
                }),
        );
    }
    menu
}

impl PortsView {
    /// Abre el menú de la fila seleccionada junto a ella (Shift+F10 / Menú).
    pub(super) fn open_keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(index), Some(row)) = (self.cursor_index(), self.cursor_row()) else {
            return;
        };
        let Some(position) = parts::row_anchor(&self.scroll, index, cx) else {
            return;
        };
        let weak = cx.entity().downgrade();
        let view = PopupMenu::build(window, cx, |menu, _, _| {
            build(menu, weak.clone(), row.clone())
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
    use crate::model::PortOwner;
    use axf_ports::PortEntry;
    use axf_workspace::{ProjectId, TabId};
    use std::net::{IpAddr, Ipv4Addr};

    fn row(name: &str, relay: Option<&'static str>, tab: Option<TabId>) -> PortRow {
        PortRow {
            entry: PortEntry {
                port: 3000,
                pid: 1234,
                addresses: vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED)],
            },
            name: name.to_owned(),
            owner: Some(PortOwner {
                project: ProjectId::new(1),
                tab,
            }),
            relay,
            distro: None,
            container: None,
            tab_title: None,
            project_name: None,
        }
    }

    fn labels(row: &PortRow) -> Vec<(String, bool)> {
        entries(row)
            .into_iter()
            .flatten()
            .map(|(label, _, _, _, enabled)| (label, enabled))
            .collect()
    }

    #[test]
    fn project_process_can_be_opened_followed_and_killed() {
        let labels = labels(&row("node.exe", None, Some(TabId::new(3))));
        assert!(
            labels
                .iter()
                .any(|(label, _)| label.contains("http://localhost:3000"))
        );
        assert!(
            labels
                .iter()
                .any(|(label, _)| label.starts_with("Ir a la terminal"))
        );
        assert!(
            labels
                .iter()
                .any(|(label, enabled)| label.starts_with("Cerrar «node.exe»") && *enabled)
        );
    }

    #[test]
    fn wsl_processes_can_be_killed_but_have_no_terminal() {
        let mut wsl = row("node", None, None);
        wsl.distro = Some("Ubuntu".into());
        assert_eq!(wsl.key(), "wsl/Ubuntu/1234:3000");
        let labels = labels(&wsl);
        assert!(
            !labels
                .iter()
                .any(|(label, _)| label.starts_with("Ir a la terminal"))
        );
        assert!(
            labels
                .iter()
                .any(|(label, enabled)| label.starts_with("Cerrar «node»") && *enabled)
        );
    }

    #[test]
    fn relays_cannot_be_killed() {
        let labels = labels(&row("wslrelay.exe", Some("WSL"), None));
        assert!(
            !labels
                .iter()
                .any(|(label, _)| label.starts_with("Ir a la terminal"))
        );
        assert!(
            labels
                .iter()
                .any(|(label, enabled)| label.starts_with("Reenviado por WSL") && !*enabled)
        );
    }
}
