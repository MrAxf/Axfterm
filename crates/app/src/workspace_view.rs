//! Vista raíz de la ventana: barra de título, sidebar, grupo de paneles,
//! panel derecho (explorador), overlays (paleta, diálogos WSL y de renombrar) y avisos. Enruta las acciones de la app al
//! modelo; no contiene lógica de dominio.

use std::rc::Rc;

use axf_config::ProfileId;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, Context, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    PathPromptOptions, Render, Styled as _, Subscription, Window, div, ease_out_quint,
};
use axf_ui::theme;
use axf_workspace::{Direction, SplitAxis};

use crate::actions::{self, WORKSPACE_CONTEXT};
use crate::askpass_dialog::{AskpassDialog, AskpassDialogEvent};
use crate::close_dialog::CloseDialog;
use crate::git::{CommitWizard, CommitWizardEvent};
use crate::model::{AppModel, CloseTarget, ModelEvent};
use crate::notifications::{NotificationsEvent, NotificationsView};
use crate::palette::{Palette, PaletteCommand, PaletteEvent};
use crate::panes::PaneGroupView;
use crate::rename_dialog::RenameDialog;
use crate::right_dock::{RightDockEvent, RightDockView};
use crate::settings::draft::SettingsSection;
use crate::settings::{SettingsEvent, SettingsView};
use crate::sidebar::rows::SidebarFilter;
use crate::sidebar::{SidebarEvent, SidebarView};
use crate::ssh_dialog::{SourceFactory, SshChoice, SshDialog, SshDialogEvent};
use crate::ssh_wizard::{SshWizard, SshWizardEvent};
use crate::statusbar::StatusBarView;
use crate::titlebar::{self, TitlebarState};
use crate::toasts::ToastStack;
use crate::wsl_dialog::{WslDialog, WslDialogEvent};

mod agent_actions;
mod close;
mod dock_actions;
mod rename;
#[cfg(feature = "studio")]
mod studio_hooks;

/// Ancho guardado de la sidebar en la base de 14 px (se escala con la fuente).
const SIDEBAR_BASE_WIDTH: f32 = 260.0;

/// Overlay modal abierto.
enum Overlay {
    Palette {
        view: Entity<Palette>,
        _subscription: Subscription,
    },
    Wsl {
        view: Entity<WslDialog>,
        _subscription: Subscription,
    },
    Ssh {
        view: Entity<SshDialog>,
        _subscription: Subscription,
    },
    SshWizard {
        view: Entity<SshWizard>,
        _subscription: Subscription,
    },
    Settings {
        view: Entity<SettingsView>,
        _subscription: Subscription,
    },
    Rename {
        view: Entity<RenameDialog>,
        _subscription: Subscription,
    },
    Close {
        view: Entity<CloseDialog>,
        _subscription: Subscription,
    },
    Commit {
        view: Entity<CommitWizard>,
        _subscription: Subscription,
    },
}

/// Vista raíz.
pub(crate) struct WorkspaceView {
    model: Entity<AppModel>,
    sidebar: Entity<SidebarView>,
    panes: Entity<PaneGroupView>,
    statusbar: Entity<StatusBarView>,
    right_dock: Entity<RightDockView>,
    /// Pila de avisos flotantes.
    toasts: Entity<ToastStack>,
    overlay: Option<Overlay>,
    /// Modal de login SSH: va por encima de cualquier otro overlay para no
    /// cerrar, por ejemplo, unos ajustes sin guardar.
    askpass: Option<(Entity<AskpassDialog>, Subscription)>,
    /// Popover de notificaciones abierto (no es modal: no oscurece).
    notifications: Option<(Entity<NotificationsView>, Subscription)>,
    sidebar_visible: bool,
    statusbar_visible: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for WorkspaceView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspaceView")
            .field("sidebar_visible", &self.sidebar_visible)
            .finish_non_exhaustive()
    }
}

impl WorkspaceView {
    pub(crate) fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let sidebar = cx.new(|cx| SidebarView::new(model.clone(), cx));
        let panes = cx.new(|cx| PaneGroupView::new(model.clone(), cx));
        let statusbar = cx.new(|cx| StatusBarView::new(model.clone(), cx));
        let right_dock = cx.new(|cx| RightDockView::new(model.clone(), cx));
        let toasts = cx.new(|cx| ToastStack::new(model.clone(), cx));
        let subscriptions = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &model,
                window,
                |this, model, event, window, cx| match event {
                    ModelEvent::FocusTerminal(terminal) => {
                        match model.read(cx).terminal_view(*terminal).cloned() {
                            Some(view) => view.update(cx, |view, cx| view.focus(window, cx)),
                            None => window.focus(&this.focus, cx),
                        }
                    }
                    ModelEvent::FocusWorkspace => this.focus_empty_pane(window, cx),
                    ModelEvent::AppearanceChanged => {
                        model.update(cx, |model, cx| model.restyle_terminals(window, cx));
                    }
                    ModelEvent::ConfigFileChanged | ModelEvent::GitRead(_) => {}
                    ModelEvent::ConfirmClose(target) => this.confirm_close(*target, window, cx),
                    ModelEvent::ShowAgentChanges(tab) => {
                        let target = model.read(cx).agent_changes(*tab).map(|changes| {
                            let badge = model.read(cx).agents.badge(*tab);
                            let label =
                                badge.map_or_else(|| "el agente".to_owned(), |badge| badge.label);
                            (changes.project, label)
                        });
                        if let Some((project, label)) = target {
                            // El panel enseña el proyecto actual.
                            if model.read(cx).workspace.current_project() != Some(project) {
                                model.update(cx, |model, cx| {
                                    model.select_project(project, window, cx)
                                });
                            }
                            this.right_dock
                                .update(cx, |dock, cx| dock.show_agent_changes(*tab, label, cx));
                        }
                    }
                    ModelEvent::RestartTab(tab) => {
                        model.update(cx, |model, cx| model.restart_terminal(*tab, window, cx));
                    }
                    ModelEvent::AskpassPending => {
                        if this.askpass.is_none() {
                            this.show_next_askpass(window, cx);
                        }
                    }
                    ModelEvent::AskpassGone(id) => {
                        let current = this
                            .askpass
                            .as_ref()
                            .is_some_and(|(view, _)| view.read(cx).request_id() == *id);
                        if current {
                            this.askpass = None;
                            this.show_next_askpass(window, cx);
                        }
                    }
                    ModelEvent::RevealPending => {
                        let reveal = model.update(cx, |model, _| model.take_pending_reveal());
                        if let Some((project, rel)) = reveal {
                            this.right_dock
                                .update(cx, |dock, cx| dock.reveal(project, &rel, cx));
                        }
                    }
                },
            ),
            cx.subscribe_in(&sidebar, window, |this, _, event, window, cx| match event {
                SidebarEvent::Dismiss => this.focus_terminal(window, cx),
            }),
            cx.subscribe_in(
                &right_dock,
                window,
                |this, _, event, window, cx| match event {
                    RightDockEvent::Dismiss => this.focus_terminal(window, cx),
                    RightDockEvent::OpenCommit(wizard) => {
                        this.open_commit(wizard.clone(), window, cx)
                    }
                },
            ),
        ];
        let view = Self {
            model,
            sidebar,
            panes,
            statusbar,
            right_dock,
            toasts,
            overlay: None,
            askpass: None,
            notifications: None,
            sidebar_visible: true,
            statusbar_visible: true,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        window.focus(&view.focus, cx);
        view.model.update(cx, |model, cx| model.start(window, cx));
        view
    }

    fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let focused = self.model.read(cx).workspace.focused().tab;
        match focused {
            Some(tab) => self
                .model
                .update(cx, |model, cx| model.activate_tab(tab, window, cx)),
            None => self.focus_empty_pane(window, cx),
        }
    }

    /// Enfoca la bienvenida del panel actual, que no tiene pestañas.
    fn focus_empty_pane(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let focused = self
            .panes
            .update(cx, |panes, cx| panes.focus_welcome(window, cx));
        if !focused {
            window.focus(&self.focus, cx);
        }
    }

    /// Devuelve el foco al overlay abierto (al cerrarse el modal de login).
    fn focus_overlay(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let handle = match &self.overlay {
            Some(Overlay::Ssh { view, .. }) => {
                view.update(cx, |dialog, cx| dialog.restore_focus(window, cx));
                return;
            }
            Some(Overlay::Palette { view, .. }) => view.focus_handle(cx),
            Some(Overlay::Wsl { view, .. }) => view.focus_handle(cx),
            Some(Overlay::SshWizard { view, .. }) => view.focus_handle(cx),
            Some(Overlay::Settings { view, .. }) => view.focus_handle(cx),
            Some(Overlay::Rename { view, .. }) => view.focus_handle(cx),
            Some(Overlay::Close { view, .. }) => view.focus_handle(cx),
            Some(Overlay::Commit { view, .. }) => view.focus_handle(cx),
            None => return,
        };
        window.focus(&handle, cx);
    }

    /// Muestra la siguiente petición de login SSH, si la hay, y activa la
    /// pestaña que la hace (las sesiones de exploración no tienen pestaña).
    fn show_next_askpass(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(request) = self.model.update(cx, |model, _| model.take_askpass()) else {
            self.askpass = None;
            if self.overlay.is_none() {
                self.focus_terminal(window, cx);
            } else {
                self.focus_overlay(window, cx);
            }
            cx.notify();
            return;
        };
        let host = self.model.read(cx).askpass_host(request.tag);
        if !crate::model::is_browse_tag(request.tag) {
            let tab = axf_workspace::TabId::new(request.tag);
            self.model
                .update(cx, |model, cx| model.activate_tab(tab, window, cx));
        }
        let dialog = cx.new(|cx| AskpassDialog::new(request, host, window, cx));
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| match event {
                AskpassDialogEvent::Done => {
                    this.askpass = None;
                    this.show_next_askpass(window, cx);
                }
            });
        self.askpass = Some((dialog, subscription));
        cx.notify();
    }

    fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if matches!(
            self.overlay,
            Some(Overlay::Settings { .. } | Overlay::Palette { .. })
        ) {
            // Lo no guardado (o el tema en vista previa de la paleta) se
            // descarta: la apariencia vuelve a la config.
            self.model
                .update(cx, |model, cx| model.set_preview(None, cx));
        }
        self.overlay = None;
        self.focus_terminal(window, cx);
        cx.notify();
    }

    /// Abre el asistente de commit (de la sección Git) en un modal. Cerrarlo
    /// conserva el borrador: el asistente es de la sección.
    fn open_commit(
        &mut self,
        wizard: Entity<CommitWizard>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let subscription = cx.subscribe_in(&wizard, window, |this, _, event, window, cx| {
            if let CommitWizardEvent::Dismiss = event {
                this.close_overlay(window, cx);
            }
        });
        wizard.update(cx, |wizard, cx| wizard.focus_step(window, cx));
        self.overlay = Some(Overlay::Commit {
            view: wizard,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Abre o cierra el popover de notificaciones.
    fn toggle_notifications(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.notifications.is_some() {
            self.close_notifications(window, cx);
            return;
        }
        // Lo que flotaba ya se ve en la lista.
        self.model
            .update(cx, |model, cx| model.clear_live_notices(cx));
        let model = self.model.clone();
        let view = cx.new(|cx| NotificationsView::new(model, window, cx));
        let subscription =
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                NotificationsEvent::Dismiss => this.close_notifications(window, cx),
            });
        self.notifications = Some((view, subscription));
        cx.notify();
    }

    fn close_notifications(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.notifications.take().is_some() {
            // Lo nuevo se ha visto: se marca al cerrar, no al abrir.
            self.model
                .update(cx, |model, cx| model.mark_notices_read(cx));
            self.focus_terminal(window, cx);
            cx.notify();
        }
    }

    /// Popover anclado sobre la campana de la barra de estado, con un fondo
    /// transparente que lo cierra al pulsar fuera.
    fn render_notifications(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let (view, _) = self.notifications.as_ref()?;
        let metrics = theme::metrics(cx);
        let bottom = if self.statusbar_visible {
            metrics.statusbar_height() + metrics.spacing_xs()
        } else {
            metrics.spacing_lg()
        };
        Some(
            div()
                .id("notifications-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_notifications(window, cx)),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(bottom)
                        .right(metrics.spacing_sm())
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(view.clone())
                        .with_animation(
                            "notifications-in",
                            Animation::new(metrics.motion_fast()).with_easing(ease_out_quint()),
                            move |this, delta| {
                                this.opacity(delta)
                                    .mb(-metrics.spacing_xs() * (1.0 - delta))
                            },
                        ),
                )
                .into_any_element(),
        )
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.notifications = None;
        if matches!(self.overlay, Some(Overlay::Palette { .. })) {
            self.close_overlay(window, cx);
            return;
        }
        let model = self.model.clone();
        let palette = cx.new(|cx| Palette::new(&model, window, cx));
        let subscription = cx.subscribe_in(&palette, window, |this, _, event, window, cx| {
            match event.clone() {
                PaletteEvent::Dismiss => this.close_overlay(window, cx),
                PaletteEvent::Run(command) => {
                    this.close_overlay(window, cx);
                    this.run_palette(command, window, cx);
                }
                PaletteEvent::PreviewTheme(name) => this.model.update(cx, |model, cx| {
                    let preview = name.map(|name| {
                        let mut config = model.config.clone();
                        config.ui.theme = name;
                        config
                    });
                    model.set_preview(preview, cx);
                }),
            }
        });
        self.overlay = Some(Overlay::Palette {
            view: palette,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Abre los ajustes (si no lo están) en `section`.
    fn open_settings_at(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !matches!(self.overlay, Some(Overlay::Settings { .. })) {
            self.open_settings(window, cx);
        }
        if let Some(Overlay::Settings { view, .. }) = &self.overlay {
            view.update(cx, |view, cx| view.show_section(section, cx));
        }
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.notifications = None;
        if matches!(self.overlay, Some(Overlay::Settings { .. })) {
            self.close_overlay(window, cx);
            return;
        }
        let model = self.model.clone();
        let settings = cx.new(|cx| SettingsView::new(model, window, cx));
        let subscription =
            cx.subscribe_in(
                &settings,
                window,
                |this, _, event, window, cx| match event {
                    SettingsEvent::Dismiss => this.close_overlay(window, cx),
                },
            );
        self.overlay = Some(Overlay::Settings {
            view: settings,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn run_palette(
        &mut self,
        command: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match command {
            PaletteCommand::Tab(tab) => self
                .model
                .update(cx, |model, cx| model.activate_tab(tab, window, cx)),
            PaletteCommand::Action(spec) => window.dispatch_action((spec.build)(), cx),
            PaletteCommand::Agent(kind) => {
                self.launch_agent(kind.as_str(), window, cx);
            }
            PaletteCommand::Profile(profile) => {
                self.model.update(cx, |model, cx| {
                    model.new_tab(None, Some(profile), None, window, cx);
                });
            }
            PaletteCommand::Theme(name) => self
                .model
                .update(cx, |model, cx| model.preview_theme(name, cx)),
        }
    }

    /// «Añadir proyecto SSH»: perfiles SSH guardados más «Nuevo perfil SSH…»
    /// y, al elegir uno, el explorador de sus carpetas. Sin perfiles va
    /// directo al asistente. Con `browse`, empieza explorando `selected`
    /// (al volver del asistente con un perfil recién creado).
    fn open_ssh_dialog(
        &mut self,
        selected: Option<ProfileId>,
        browse: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let model = self.model.read(cx);
        let hosts: Vec<SshChoice> = model
            .ssh_profiles()
            .map(|profile| SshChoice {
                id: profile.id.clone(),
                name: profile.name.clone(),
                detail: model.ssh_target_label(&profile.id).unwrap_or_default(),
            })
            .collect();
        if hosts.is_empty() {
            self.open_ssh_wizard(true, window, cx);
            return;
        }
        let sources = self.ssh_sources();
        let dialog =
            cx.new(|cx| SshDialog::new(hosts, selected.as_ref(), browse, sources, window, cx));
        self.show_ssh_dialog(dialog, window, cx);
    }

    /// Sesiones de exploración de los perfiles, con el login en el modal.
    fn ssh_sources(&self) -> SourceFactory {
        let model = self.model.downgrade();
        Rc::new(move |profile, cx| {
            model
                .update(cx, |model, _| model.ssh_browse_source(profile))
                .ok()
                .flatten()
        })
    }

    fn show_ssh_dialog(
        &mut self,
        dialog: Entity<SshDialog>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| {
                match event.clone() {
                    SshDialogEvent::Cancel => this.close_overlay(window, cx),
                    SshDialogEvent::Submit { profile, root } => {
                        this.overlay = None;
                        this.model.update(cx, |model, cx| {
                            model.add_ssh_project(profile, root, window, cx);
                        });
                        cx.notify();
                    }
                    SshDialogEvent::NewProfile => this.open_ssh_wizard(true, window, cx),
                }
            });
        self.overlay = Some(Overlay::Ssh {
            view: dialog,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Asistente «Nuevo perfil SSH». Con `for_project` se abrió desde
    /// «Añadir proyecto SSH»: al guardar sigue explorando el perfil nuevo y
    /// al cancelar vuelve a la lista (si hay perfiles).
    fn open_ssh_wizard(
        &mut self,
        for_project: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let config = self.model.read(cx).config.clone();
        let wizard = cx.new(|cx| SshWizard::new(config, window, cx));
        let subscription = cx.subscribe_in(
            &wizard,
            window,
            move |this, wizard, event, window, cx| match event.clone() {
                SshWizardEvent::Cancel => {
                    let any = this.model.read(cx).ssh_profiles().next().is_some();
                    if for_project && any {
                        this.open_ssh_dialog(None, false, window, cx);
                    } else {
                        this.close_overlay(window, cx);
                    }
                }
                SshWizardEvent::Save(profile) => {
                    this.save_ssh_profile(wizard.clone(), profile, for_project, window, cx);
                }
            },
        );
        self.overlay = Some(Overlay::SshWizard {
            view: wizard,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Escribe el perfil del asistente en `config.toml`. Si falla, el
    /// asistente sigue abierto con el error.
    fn save_ssh_profile(
        &mut self,
        wizard: Entity<SshWizard>,
        profile: axf_config::Profile,
        for_project: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        wizard.update(cx, |wizard, cx| wizard.set_saving(true, None, cx));
        let name = profile.name.clone();
        let task = self
            .model
            .update(cx, |model, cx| model.save_ssh_profile(profile, cx));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(id) if for_project => this.open_ssh_dialog(Some(id), true, window, cx),
                Ok(_) => {
                    this.close_overlay(window, cx);
                    this.model.update(cx, |model, cx| {
                        model.notify_success(format!("Perfil SSH «{name}» guardado"), None, cx);
                    });
                }
                Err(error) => wizard.update(cx, |wizard, cx| {
                    wizard.set_saving(false, Some(format!("No se pudo guardar: {error}")), cx);
                }),
            })
            .ok();
        })
        .detach();
    }

    fn open_wsl_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !cfg!(windows) {
            return;
        }
        let mut distros: Vec<String> = self
            .model
            .read(cx)
            .profiles()
            .filter_map(axf_config::Profile::wsl_distro)
            .collect();
        distros.dedup();
        let dialog = cx.new(|cx| WslDialog::new(distros, window, cx));
        self.show_wsl_dialog(dialog, window, cx);
    }

    /// Muestra el diálogo WSL y atiende su resultado.
    fn show_wsl_dialog(
        &mut self,
        dialog: Entity<WslDialog>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| {
                match event.clone() {
                    WslDialogEvent::Cancel => this.close_overlay(window, cx),
                    WslDialogEvent::Submit { distro, root } => {
                        this.overlay = None;
                        this.model.update(cx, |model, cx| {
                            model.add_wsl_project(distro, root, window, cx);
                        });
                        cx.notify();
                    }
                }
            });
        self.overlay = Some(Overlay::Wsl {
            view: dialog,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn add_project(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Añadir proyecto".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                this.update_in(cx, |this, window, cx| {
                    for path in paths {
                        this.model
                            .update(cx, |model, cx| model.add_local_project(path, window, cx));
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn with_model(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        f: impl FnOnce(&mut AppModel, &mut Window, &mut Context<'_, AppModel>),
    ) {
        self.model.update(cx, |model, cx| f(model, window, cx));
    }

    fn set_filter(&mut self, filter: SidebarFilter, cx: &mut Context<'_, Self>) {
        self.set_sidebar_visible(true, cx);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_filter(filter, cx));
    }

    /// Muestra u oculta la sidebar; oculta queda su raíl.
    fn set_sidebar_visible(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        self.sidebar_visible = visible;
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_collapsed(!visible, cx));
        cx.notify();
    }

    fn titlebar_state(&self, cx: &Context<'_, Self>) -> TitlebarState {
        let model = self.model.read(cx);
        let workspace = &model.workspace;
        let context = workspace
            .current_project()
            .and_then(|project| workspace.project(project))
            .map(|project| {
                let tab = workspace.focused().tab.and_then(|tab| workspace.tab(tab));
                (project.name.clone(), tab.map(|tab| tab.title.clone()))
            });
        TitlebarState { context }
    }

    /// Pila de avisos sobre la barra de estado. Con el popover abierto no
    /// se pinta: los avisos ya se ven en él.
    fn render_notices(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if self.notifications.is_some() {
            return None;
        }
        let metrics = theme::metrics(cx);
        let bottom = if self.statusbar_visible {
            metrics.statusbar_height() + metrics.spacing_sm()
        } else {
            metrics.spacing_lg()
        };
        Some(
            div()
                .absolute()
                .bottom(bottom)
                .right(metrics.spacing_md())
                .child(self.toasts.clone())
                .into_any_element(),
        )
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let sidebar_width = metrics
            .sidebar_width(SIDEBAR_BASE_WIDTH)
            .min(window.viewport_size().width * 0.4);
        // La zona de agentes de la barra de estado va justo bajo la sidebar.
        let lead = if self.sidebar_visible {
            sidebar_width
        } else {
            metrics.rail_width()
        };
        let collapsed = !self.sidebar_visible;
        self.statusbar
            .update(cx, |bar, cx| bar.set_lead(lead, collapsed, cx));
        let titlebar = titlebar::render(self.titlebar_state(cx), window, cx);
        let overlay = self.overlay.as_ref().map(|overlay| match overlay {
            Overlay::Palette { view, .. } => view.clone().into_any_element(),
            Overlay::Wsl { view, .. } => view.clone().into_any_element(),
            Overlay::Ssh { view, .. } => view.clone().into_any_element(),
            Overlay::SshWizard { view, .. } => view.clone().into_any_element(),
            Overlay::Settings { view, .. } => view.clone().into_any_element(),
            Overlay::Rename { view, .. } => view.clone().into_any_element(),
            Overlay::Close { view, .. } => view.clone().into_any_element(),
            Overlay::Commit { view, .. } => view.clone().into_any_element(),
        });
        let notices = self.render_notices(cx);
        let notifications = self.render_notifications(cx);

        let root = Self::with_agent_actions(div().id("workspace"), cx);
        let root = Self::with_rename_actions(root, cx);
        let root = Self::with_dock_actions(root, cx);
        root.key_context(WORKSPACE_CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(ui.chrome)
            .text_color(ui.text)
            .font_family(theme::state(cx).fonts.ui.clone())
            .on_action(cx.listener(|this, _: &actions::Quit, window, cx| {
                let state = crate::window_state::capture(window, cx);
                this.model
                    .update(cx, |model, cx| model.request_quit(state, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::ToggleSidebar, window, cx| {
                this.set_sidebar_visible(!this.sidebar_visible, cx);
                if !this.sidebar_visible {
                    this.focus_terminal(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &actions::ToggleStatusBar, _, cx| {
                this.statusbar_visible = !this.statusbar_visible;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &actions::FocusSidebar, window, cx| {
                this.set_sidebar_visible(true, cx);
                this.sidebar
                    .update(cx, |sidebar, cx| sidebar.focus_list(window, cx));
            }))
            .on_action(cx.listener(|this, _: &actions::ShowAll, _, cx| {
                this.set_filter(SidebarFilter::All, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ShowAgents, _, cx| {
                this.set_filter(SidebarFilter::Agents, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ShowShells, _, cx| {
                this.set_filter(SidebarFilter::Shells, cx)
            }))
            .on_action(
                cx.listener(|this, _: &actions::ToggleNotifications, window, cx| {
                    this.toggle_notifications(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &actions::OpenLatestNotice, window, cx| {
                    let latest = this.model.read(cx).latest_notice_target();
                    match latest {
                        Some(id) => crate::toasts::activate_notice(&this.model, id, window, cx),
                        None => this.toggle_notifications(window, cx),
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &actions::DismissNotices, _, cx| {
                this.model
                    .update(cx, |model, cx| model.clear_live_notices(cx));
            }))
            .on_action(cx.listener(|this, _: &actions::OpenPalette, window, cx| {
                this.open_palette(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &actions::AddProject, window, cx| {
                    this.add_project(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &actions::AddSshProject, window, cx| {
                this.open_ssh_dialog(None, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::NewSshProfile, window, cx| {
                this.open_ssh_wizard(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::AddWslProject, window, cx| {
                this.open_wsl_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::NewTab, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    let pane = model.workspace.focused().pane;
                    model.new_tab(None, None, Some(pane), window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &actions::CloseTab, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    if let Some(tab) = model.workspace.focused().tab {
                        model.request_close(CloseTarget::Tab(tab), window, cx);
                    }
                });
            }))
            .on_action(cx.listener(|this, _: &actions::NextTab, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.cycle_tab(1, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::PreviousTab, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.cycle_tab(-1, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::RestartTab, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    if let Some(tab) = model.workspace.focused().tab {
                        model.restart_terminal(tab, window, cx);
                    }
                });
            }))
            .on_action(
                cx.listener(|this, _: &actions::MoveTabNextPane, window, cx| {
                    this.with_model(window, cx, |model, window, cx| {
                        model.move_tab_next_pane(window, cx)
                    });
                }),
            )
            .on_action(cx.listener(|this, _: &actions::SplitRight, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.split_focused(SplitAxis::Horizontal, window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &actions::SplitDown, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.split_focused(SplitAxis::Vertical, window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &actions::ClosePane, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    let pane = model.workspace.focused().pane;
                    model.request_close(CloseTarget::Pane(pane), window, cx);
                });
            }))
            .on_action(cx.listener(|this, _: &actions::FocusLeft, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.focus_direction(Direction::Left, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::FocusRight, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.focus_direction(Direction::Right, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::FocusUp, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.focus_direction(Direction::Up, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::FocusDown, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.focus_direction(Direction::Down, window, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &actions::NextProject, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    model.cycle_project(1, window, cx)
                });
            }))
            .on_action(
                cx.listener(|this, _: &actions::PreviousProject, window, cx| {
                    this.with_model(window, cx, |model, window, cx| {
                        model.cycle_project(-1, window, cx)
                    });
                }),
            )
            .on_action(cx.listener(|this, _: &actions::NextAttention, window, cx| {
                this.with_model(window, cx, |model, window, cx| {
                    match model.next_attention() {
                        Some(tab) => model.activate_tab(tab, window, cx),
                        None => model.notify_info("No hay agentes activos", None, None, cx),
                    }
                });
            }))
            .on_action(cx.listener(|this, _: &actions::NextTheme, _, cx| {
                this.model.update(cx, |model, cx| model.next_theme(cx));
            }))
            .on_action(cx.listener(
                |this, _: &actions::settings_section::Containers, window, cx| {
                    this.open_settings_at(SettingsSection::Containers, window, cx);
                },
            ))
            .on_action(
                cx.listener(|this, _: &actions::settings_section::Ports, window, cx| {
                    this.open_settings_at(SettingsSection::Ports, window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &actions::settings_section::Git, window, cx| {
                    this.open_settings_at(SettingsSection::Git, window, cx);
                }),
            )
            .on_action(cx.listener(|this, _: &actions::OpenSettings, window, cx| {
                this.open_settings(window, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::OpenConfig, _, cx| {
                let path = this.model.read(cx).paths.config.clone();
                cx.open_with_system(&path);
            }))
            .child(titlebar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // Sin barra de estado, las tarjetas (sidebar, paneles y
                    // panel derecho) dejan el mismo canal de chrome debajo.
                    .when(!self.statusbar_visible, |this| {
                        this.pb(metrics.canvas_gap())
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .h_full()
                            .w(if self.sidebar_visible {
                                sidebar_width
                            } else {
                                metrics.rail_width()
                            })
                            .when(self.sidebar_visible, |this| this.pl(metrics.canvas_gap()))
                            .child(self.sidebar.clone()),
                    )
                    // El área central deja un canal de chrome alrededor de las
                    // tarjetas de los paneles.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pl(metrics.canvas_gap())
                            .pr(metrics.canvas_gap())
                            .child(self.panes.clone()),
                    )
                    .child(self.right_dock.clone()),
            )
            .when(self.statusbar_visible, |this| {
                this.child(self.statusbar.clone())
            })
            .when_some(overlay, |this, overlay| {
                // El fondo ocluye el ratón: ni clics, ni rueda ni movimiento
                // llegan a la terminal de debajo (le robarían el foco). Un clic
                // fuera del overlay lo cierra.
                this.child(
                    div()
                        .id("overlay-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .pt(metrics.titlebar_height() * 2.5)
                        .bg(ui.overlay.opacity(0.75))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                        )
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(overlay)
                                .with_animation(
                                    "overlay-in",
                                    Animation::new(metrics.motion_base())
                                        .with_easing(ease_out_quint()),
                                    move |this, delta| {
                                        this.opacity(delta)
                                            .mt(-metrics.spacing_sm() * (1.0 - delta))
                                    },
                                ),
                        ),
                )
            })
            .when_some(
                self.askpass.as_ref().map(|(view, _)| view.clone()),
                |this, dialog| {
                    // Sin cierre al hacer clic fuera: ssh espera una respuesta.
                    this.child(
                        div()
                            .id("askpass-backdrop")
                            .absolute()
                            .inset_0()
                            .flex()
                            .justify_center()
                            .pt(metrics.titlebar_height() * 2.5)
                            .bg(ui.overlay.opacity(0.75))
                            .occlude()
                            .child(div().child(dialog).with_animation(
                                "askpass-in",
                                Animation::new(metrics.motion_base()).with_easing(ease_out_quint()),
                                move |this, delta| {
                                    this.opacity(delta)
                                        .mt(-metrics.spacing_sm() * (1.0 - delta))
                                },
                            )),
                    )
                },
            )
            .children(notices)
            .children(notifications)
    }
}
