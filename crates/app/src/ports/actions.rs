//! Acciones sobre un puerto: las comparten el menú, los botones de cada fila
//! y los atajos de la sección.

use axf_ui::gpui::{App, Context, Window};
use axf_workspace::ProjectId;

use super::{Confirm, PortRow, PortsView};

/// Acción de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    /// Abre `http://…` en el navegador por defecto.
    Open,
    /// Abre `https://…` en el navegador por defecto.
    OpenHttps,
    CopyUrl,
    CopyPid,
    /// Enfoca la pestaña de la que desciende el proceso.
    GoToTerminal,
    /// `logs -f` del contenedor en una pestaña nueva.
    Logs,
    /// Pide confirmación y luego cierra el proceso y sus descendientes.
    Kill,
}

impl PortsView {
    /// Ejecuta `action` sobre `row`.
    pub(crate) fn run(
        &mut self,
        row: PortRow,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match action {
            RowAction::Open => cx.open_url(&row.entry.url("http")),
            RowAction::OpenHttps => cx.open_url(&row.entry.url("https")),
            RowAction::CopyUrl => {
                let url = row.entry.url("http");
                self.model.update(cx, |model, cx| model.copy_text(url, cx));
            }
            RowAction::CopyPid => {
                if row.entry.pid == 0 {
                    return;
                }
                let pid = row.entry.pid.to_string();
                self.model.update(cx, |model, cx| model.copy_text(pid, cx));
            }
            RowAction::GoToTerminal => {
                if let Some(tab) = row.owner.and_then(|owner| owner.tab) {
                    self.model
                        .update(cx, |model, cx| model.activate_tab(tab, window, cx));
                }
            }
            RowAction::Logs => {
                if let (Some(container), Some(project)) =
                    (&row.container, self.logs_project(&row, cx))
                {
                    let (id, name) = (container.id.clone(), container.name.clone());
                    self.model.update(cx, |model, cx| {
                        model.container_logs(project, &id, &name, window, cx);
                    });
                }
            }
            RowAction::Kill => {
                if let Some(container) = &row.container {
                    let text = format!(
                        "«{}» lo publica un contenedor: detenlo desde Contenedores.",
                        container.label
                    );
                    self.model
                        .update(cx, |model, cx| model.notify_warning(text, cx));
                    return;
                }
                if let Some(relay) = row.relay {
                    let text = format!(
                        "«{}» reenvía un puerto de {relay}: ciérralo desde su origen.",
                        row.label()
                    );
                    self.model
                        .update(cx, |model, cx| model.notify_warning(text, cx));
                    return;
                }
                if !row.killable() {
                    return;
                }
                self.confirm = Some(Confirm::Kill {
                    key: row.key(),
                    pid: row.entry.pid,
                    distro: row.distro.clone(),
                    label: row.label(),
                });
                cx.notify();
            }
        }
    }

    /// Proyecto en el que abrir los logs del contenedor de `row`: el suyo o
    /// el actual, si usa el mismo engine.
    pub(super) fn logs_project(&self, row: &PortRow, cx: &App) -> Option<ProjectId> {
        let distro = row.container.as_ref()?.distro.as_deref();
        let model = self.model.read(cx);
        let owner = row.owner.map(|owner| owner.project);
        owner.into_iter().chain(self.project).find(|project| {
            model
                .container_engine(*project)
                .is_some_and(|engine| engine.distro() == distro)
        })
    }

    /// Ejecuta la acción confirmada.
    pub(super) fn accept_confirm(&mut self, cx: &mut Context<'_, Self>) {
        let Some(Confirm::Kill {
            key,
            pid,
            distro,
            label,
        }) = self.confirm.take()
        else {
            return;
        };
        let task = self.model.update(cx, |model, cx| {
            model.kill_port_process(pid, distro, label, cx)
        });
        self.busy.insert(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |this, cx| {
                this.busy.remove(&key);
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Cancela la confirmación abierta.
    pub(super) fn cancel_confirm(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }
}
