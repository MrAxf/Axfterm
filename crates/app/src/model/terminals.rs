//! Terminales vivas: creación perezosa, señales y reinicio.

use std::time::SystemTime;

use axf_agents::{AgentSignal, ShellStatus};
use axf_core::{GraphicsConfig, TerminalSnapshot};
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
    /// Leyendo el historial guardado fuera del hilo de UI; la vista se crea
    /// al terminar.
    Loading,
}

impl std::fmt::Debug for TerminalSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Live { .. } => f.write_str("Live"),
            Self::Failed(error) => f.debug_tuple("Failed").field(error).finish(),
            Self::Loading => f.write_str("Loading"),
        }
    }
}

impl AppModel {
    /// Vista de la terminal, si ya existe.
    pub(crate) fn terminal_view(&self, terminal: TerminalId) -> Option<&Entity<TerminalView>> {
        match self.terminals.get(&terminal)? {
            TerminalSlot::Live { view, .. } => Some(view),
            TerminalSlot::Failed(_) | TerminalSlot::Loading => None,
        }
    }

    /// Error de arranque de la terminal, si lo hubo.
    pub(crate) fn terminal_error(&self, terminal: TerminalId) -> Option<&str> {
        match self.terminals.get(&terminal)? {
            TerminalSlot::Failed(error) => Some(error),
            TerminalSlot::Live { .. } | TerminalSlot::Loading => None,
        }
    }

    /// Crea la terminal de una pestaña si aún no existe.
    ///
    /// Una pestaña restaurada lee antes su historial en segundo plano; la
    /// vista se crea al terminar la lectura.
    pub(crate) fn ensure_terminal(
        &mut self,
        tab_id: TabId,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(terminal) = self.workspace.tab(tab_id).map(|tab| tab.terminal_id) else {
            return;
        };
        if self.terminals.contains_key(&terminal) {
            return;
        }
        if !self.restorable.remove(&terminal) || !self.history.is_enabled() {
            self.start_terminal(tab_id, None, focus, window, cx);
            return;
        }
        self.terminals.insert(terminal, TerminalSlot::Loading);
        let store = self.history.clone();
        let load = cx
            .background_executor()
            .spawn(async move { store.load_or_discard(terminal) });
        cx.spawn_in(window, async move |this, cx| {
            let snapshot = load.await;
            let _ = this.update_in(cx, |model, window, cx| {
                // La pestaña pudo cerrarse mientras tanto.
                if matches!(model.terminals.get(&terminal), Some(TerminalSlot::Loading)) {
                    model.terminals.remove(&terminal);
                    // Mientras cargaba se pudo pasar a otra pestaña o proyecto.
                    let focus = focus && model.workspace.focused().tab == Some(tab_id);
                    model.start_terminal(tab_id, snapshot, focus, window, cx);
                    if focus {
                        cx.emit(ModelEvent::FocusTerminal(terminal));
                    }
                }
            });
        })
        .detach();
    }

    /// Arranca la terminal de una pestaña, con su historial si lo hay, y
    /// programa lo que había que reabrir en ella (agente, texto pendiente).
    fn start_terminal(
        &mut self,
        tab_id: TabId,
        restore: Option<TerminalSnapshot>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(tab) = self.workspace.tab(tab_id).cloned() else {
            return;
        };
        let Some(project) = self.workspace.project(tab.project_id).cloned() else {
            return;
        };
        let Some(profile) = self.profile(&tab.profile_id).cloned() else {
            let message = format!(
                "El perfil «{}» ya no existe (ni en config.toml ni en ~/.ssh/config).",
                tab.profile_id.as_str()
            );
            self.terminals
                .insert(tab.terminal_id, TerminalSlot::Failed(message));
            cx.notify();
            return;
        };
        // Un agente que se va a reanudar arranca donde corría: su CLI busca la
        // sesión por directorio.
        let cwd = tab
            .resume
            .agent
            .as_ref()
            .and_then(|agent| agent.cwd.as_deref())
            .or(tab.cwd.as_deref());
        let agent_env = if self.config.agents.fullscreen_tui {
            self.agents.registry().tab_env()
        } else {
            Vec::new()
        };
        let mut plan = match spawn_plan::plan(&profile, &project, cwd, &agent_env) {
            Ok(plan) => plan,
            Err(error) => {
                self.terminals
                    .insert(tab.terminal_id, TerminalSlot::Failed(error.to_string()));
                cx.notify();
                return;
            }
        };
        // Una pestaña SSH pide contraseña y passphrase con el modal.
        if profile.ssh_host().is_some() {
            let env = self.askpass_env(tab_id);
            plan.spec.env.extend(env);
        }
        self.add_control_env(&mut plan.spec, tab_id, &tab, &profile);
        let style = appearance::terminal_style(cx, &self.config.terminal);
        let options = TerminalOptions {
            restore,
            scrollback: self.config.terminal.scrollback_lines as usize,
            focus,
            graphics: GraphicsConfig {
                enabled: self.config.terminal.inline_images,
                memory_limit: self.config.terminal.image_memory_mb as usize * 1024 * 1024,
            },
            links: self.link_settings(),
            link_context: self.link_context(tab.project_id),
            restart_label: profile.ssh_host().is_some().then_some("Reconectar"),
        };
        let view = cx.new(|cx| TerminalView::new(window, cx, style, plan.cwd, &plan.spec, options));
        let terminal = tab.terminal_id;
        let subscription = cx.subscribe(&view, move |model, _, event, cx| match event {
            TerminalViewEvent::SignalsPending => model.drain_signals(terminal, cx),
            TerminalViewEvent::OpenLink(link) => model.open_link(terminal, link, cx),
            TerminalViewEvent::RestartRequested => cx.emit(ModelEvent::RestartTab(tab_id)),
        });
        self.terminals.insert(
            terminal,
            TerminalSlot::Live {
                view,
                _signals: subscription,
            },
        );
        let resume = self.workspace.take_tab_resume(tab_id);
        if resume.is_empty() {
            cx.notify();
        } else {
            let steps = self.resume_steps(tab_id, resume);
            self.queue_launch_steps(terminal, steps, cx);
            self.changed(cx);
        }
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
        // Un reinicio arranca limpio: sin historial ni agente que reabrir.
        self.restorable.remove(&terminal);
        self.forget_resume(tab_id);
        self.workspace.take_tab_resume(tab_id);
        self.ensure_terminal(tab_id, true, window, cx);
        cx.emit(ModelEvent::FocusTerminal(terminal));
    }

    /// Ids de las terminales creadas.
    pub(super) fn terminal_ids(&self) -> impl Iterator<Item = TerminalId> + '_ {
        self.terminals.keys().copied()
    }

    /// Suelta la terminal de una pestaña cerrada (el `Drop` mata el proceso)
    /// y borra su historial guardado.
    pub(super) fn drop_terminal(&mut self, terminal: TerminalId, cx: &mut Context<'_, Self>) {
        self.terminals.remove(&terminal);
        self.restorable.remove(&terminal);
        self.prune_control();
        if self.history.is_enabled() {
            let store = self.history.clone();
            cx.background_executor()
                .spawn(async move { store.remove(terminal) })
                .detach();
        }
    }

    /// Re-estila todas las terminales tras un cambio de tema o fuente.
    pub(crate) fn restyle_terminals(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let style = appearance::terminal_style(cx, &self.effective_config().terminal);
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
                // El eco de lo que teclea el usuario no es actividad del agente.
                let recent = view
                    .last_unprompted_output_at()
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
