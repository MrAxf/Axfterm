//! Terminales vivas: creación perezosa, señales y reinicio.

use std::time::SystemTime;

use axf_agents::{AgentSignal, ShellStatus};
use axf_term_view::{TerminalOptions, TerminalSignal, TerminalView, TerminalViewEvent};
use axf_ui::gpui::{AppContext as _, Context, Entity, Subscription, Window};
use axf_workspace::{TabId, TerminalId};

use super::{AppModel, ModelEvent};
use crate::{appearance, spawn_plan};

/// Terminal de una pestaña.
pub(crate) enum TerminalSlot {
    /// Vista viva.
    Live {
        view: Entity<TerminalView>,
        _signals: Subscription,
    },
    /// El perfil o el proyecto no permiten arrancar: error visible.
    Failed(String),
}

impl std::fmt::Debug for TerminalSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Live { .. } => f.write_str("Live"),
            Self::Failed(error) => f.debug_tuple("Failed").field(error).finish(),
        }
    }
}

impl AppModel {
    /// Vista de la terminal, si ya existe.
    pub(crate) fn terminal_view(&self, terminal: TerminalId) -> Option<&Entity<TerminalView>> {
        match self.terminals.get(&terminal)? {
            TerminalSlot::Live { view, .. } => Some(view),
            TerminalSlot::Failed(_) => None,
        }
    }

    /// Error de arranque de la terminal, si lo hubo.
    pub(crate) fn terminal_error(&self, terminal: TerminalId) -> Option<&str> {
        match self.terminals.get(&terminal)? {
            TerminalSlot::Failed(error) => Some(error),
            TerminalSlot::Live { .. } => None,
        }
    }

    /// Crea la terminal de una pestaña si aún no existe.
    pub(crate) fn ensure_terminal(
        &mut self,
        tab_id: TabId,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(tab) = self.workspace.tab(tab_id).cloned() else {
            return;
        };
        if self.terminals.contains_key(&tab.terminal_id) {
            return;
        }
        let Some(project) = self.workspace.project(tab.project_id).cloned() else {
            return;
        };
        let Some(profile) = self.config.profile(&tab.profile_id).cloned() else {
            let message = format!(
                "El perfil «{}» no existe en config.toml.",
                tab.profile_id.as_str()
            );
            self.terminals
                .insert(tab.terminal_id, TerminalSlot::Failed(message));
            cx.notify();
            return;
        };
        let plan = match spawn_plan::plan(&profile, &project, tab.cwd.as_deref()) {
            Ok(plan) => plan,
            Err(error) => {
                self.terminals
                    .insert(tab.terminal_id, TerminalSlot::Failed(error.to_string()));
                cx.notify();
                return;
            }
        };
        let style = appearance::terminal_style(cx, self.config.terminal.cursor_blink);
        let options = TerminalOptions {
            restore: None,
            scrollback: self.config.terminal.scrollback_lines as usize,
            focus,
        };
        let view = cx.new(|cx| TerminalView::new(window, cx, style, plan.cwd, &plan.spec, options));
        let terminal = tab.terminal_id;
        let subscription = cx.subscribe(&view, move |model, _, event, cx| match event {
            TerminalViewEvent::SignalsPending => model.drain_signals(terminal, cx),
        });
        self.terminals.insert(
            terminal,
            TerminalSlot::Live {
                view,
                _signals: subscription,
            },
        );
        cx.notify();
    }

    /// Cierra y vuelve a arrancar la terminal de una pestaña.
    pub(crate) fn restart_terminal(
        &mut self,
        tab_id: TabId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(terminal) = self.workspace.tab(tab_id).map(|tab| tab.terminal_id) else {
            return;
        };
        self.terminals.remove(&terminal);
        self.agents.forget(tab_id);
        self.ensure_terminal(tab_id, true, window, cx);
        cx.emit(ModelEvent::FocusTerminal(terminal));
    }

    /// Ids de las terminales creadas.
    pub(super) fn terminal_ids(&self) -> impl Iterator<Item = TerminalId> + '_ {
        self.terminals.keys().copied()
    }

    /// Suelta la terminal de una pestaña cerrada (el `Drop` mata el proceso).
    pub(super) fn drop_terminal(&mut self, terminal: TerminalId) {
        self.terminals.remove(&terminal);
    }

    /// Re-estila todas las terminales tras un cambio de tema o fuente.
    pub(crate) fn restyle_terminals(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let blink = self.effective_config().terminal.cursor_blink;
        let style = appearance::terminal_style(cx, blink);
        for slot in self.terminals.values() {
            if let TerminalSlot::Live { view, .. } = slot {
                view.update(cx, |view, cx| view.update_style(window, cx, style.clone()));
            }
        }
    }

    /// PID raíz de cada terminal viva, por pestaña.
    pub(super) fn tab_pids(&self, cx: &Context<'_, Self>) -> Vec<(TabId, Option<u32>, bool)> {
        self.workspace
            .tabs()
            .filter_map(|(tab_id, tab)| {
                let view = self.terminal_view(tab.terminal_id)?.read(cx);
                let recent = view
                    .last_output_at()
                    .is_some_and(|at| at.elapsed() < super::agents::RECENT_OUTPUT);
                Some((tab_id, view.pid(), recent))
            })
            .collect()
    }

    /// Procesa las señales que acumuló una terminal.
    fn drain_signals(&mut self, terminal: TerminalId, cx: &mut Context<'_, Self>) {
        let Some(view) = self.terminal_view(terminal).cloned() else {
            return;
        };
        let Some(tab_id) = self.workspace.tab_for_terminal(terminal) else {
            return;
        };
        let signals = view.update(cx, |view, _| view.take_signals());
        let mut agent_signals = Vec::new();
        let mut shell = ShellStatus::Running;
        let mut workspace_changed = false;
        for signal in signals {
            match signal {
                TerminalSignal::ProgramStatus(status) => {
                    if let Some(report) = super::agents::report_from_status(&status) {
                        agent_signals.push(AgentSignal::Report(report));
                    }
                }
                TerminalSignal::Bell => agent_signals.push(AgentSignal::Bell),
                TerminalSignal::Notification(message) => {
                    agent_signals.push(AgentSignal::Notification { message });
                }
                TerminalSignal::TitleChanged(title) => {
                    if let Some(title) = title {
                        let title = title.trim().to_owned();
                        // Sirve para validar las pistas de título de los agentes.
                        tracing::debug!(%title, "título de terminal");
                        if !title.is_empty() && !is_executable_title(&title) {
                            workspace_changed |=
                                self.workspace.set_tab_title(tab_id, title.clone());
                        }
                        agent_signals.push(AgentSignal::Title(title));
                    }
                }
                TerminalSignal::CwdChanged(path) => {
                    let cwd = path.to_string_lossy().into_owned();
                    workspace_changed |= self.workspace.set_tab_cwd(tab_id, Some(cwd));
                }
                TerminalSignal::Output => {}
                TerminalSignal::Exited(info) => {
                    shell = ShellStatus::Exited {
                        success: info.is_some_and(|info| info.success),
                    };
                }
            }
        }
        let agents_changed =
            self.reconcile_tab(tab_id, shell, None, &agent_signals, SystemTime::now(), cx);
        if workspace_changed {
            self.changed(cx);
        } else if agents_changed || matches!(shell, ShellStatus::Exited { .. }) {
            cx.notify();
        }
    }
}

/// Los shells de Windows ponen como título la ruta de su ejecutable; no
/// aporta nada frente al nombre del perfil, así que se ignora.
fn is_executable_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    std::path::Path::new(title).is_absolute() && lower.ends_with(".exe")
}

#[cfg(test)]
mod title_tests {
    use super::is_executable_title;

    #[test]
    fn ignora_rutas_de_ejecutable() {
        assert!(is_executable_title(
            r"C:\Program Files\PowerShell\pwsh.exe"
        ));
        assert!(!is_executable_title("vim main.rs"));
        assert!(!is_executable_title("~/proyecto"));
    }
}
