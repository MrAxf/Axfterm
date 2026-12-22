//! Ganchos de Studio sobre la vista raíz (solo con la feature `studio`).

use axf_ui::gpui::{AppContext as _, Context, Window};

use super::WorkspaceView;

impl WorkspaceView {
    /// Siembra la demo en el modelo.
    pub(crate) fn studio_seed(&mut self, seed: crate::studio::Seed, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_seed(seed, cx));
    }

    /// Rellena las shells de la demo con algo de salida.
    pub(crate) fn studio_type_in_shells(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.model
            .update(cx, |model, cx| model.studio_type_in_shells(window, cx));
    }

    /// Estado neutro entre escenas: sin overlays ni avisos.
    pub(crate) fn studio_reset(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.overlay = None;
        self.askpass = None;
        if let Some(view) = self.studio_focused_terminal(cx) {
            view.update(cx, |view, cx| view.close_find(window, cx));
        }
        self.studio_select_project(0, window, cx);
        self.notifications = None;
        self.set_sidebar_visible(true, cx);
        self.sidebar.update(cx, |sidebar, cx| sidebar.hide_peek(cx));
        self.model.update(cx, |model, cx| {
            model.studio_clear_notices(cx);
            model.set_preview(None, cx);
        });
        cx.notify();
    }

    /// Ligaduras de Cascadia Code activas en la terminal enfocada.
    pub(crate) fn studio_ligatures(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_ligatures(true, cx));
    }

    /// La misma muestra con las ligaduras apagadas.
    pub(crate) fn studio_ligatures_off(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.model
            .update(cx, |model, cx| model.studio_ligatures(false, cx));
    }

    /// Modo pistas sobre la terminal enfocada (salida de `dir` de la demo).
    pub(crate) fn studio_link_hints(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let view = model
            .workspace
            .focused()
            .tab
            .and_then(|tab| model.workspace.tab(tab))
            .and_then(|tab| model.terminal_view(tab.terminal_id))
            .cloned();
        if let Some(view) = view {
            view.update(cx, |view, cx| view.start_link_hints(cx));
        }
    }

    /// Barra de búsqueda abierta sobre la terminal enfocada (salida de `dir`
    /// de la demo), con varias coincidencias resaltadas.
    pub(crate) fn studio_find(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(view) = self.studio_focused_terminal(cx) {
            view.update(cx, |view, cx| view.find(Some("main"), window, cx));
        }
    }

    /// Terminal de la pestaña enfocada.
    fn studio_focused_terminal(
        &self,
        cx: &Context<'_, Self>,
    ) -> Option<axf_ui::gpui::Entity<axf_term_view::TerminalView>> {
        let model = self.model.read(cx);
        model
            .workspace
            .focused()
            .tab
            .and_then(|tab| model.workspace.tab(tab))
            .and_then(|tab| model.terminal_view(tab.terminal_id))
            .cloned()
    }

    /// Segundo proyecto seleccionado: sus paneles en lugar de los del primero.
    pub(crate) fn studio_other_project(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.studio_select_project(1, window, cx);
    }

    /// Último proyecto, sin terminales: bienvenida con su nombre.
    pub(crate) fn studio_empty_project(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let last = self.model.read(cx).workspace.projects().len() - 1;
        self.studio_select_project(last, window, cx);
    }

    fn studio_select_project(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.model.update(cx, |model, cx| {
            let project = model.workspace.projects().get(index).map(|entry| entry.id);
            if let Some(project) = project {
                model.select_project(project, window, cx);
            }
        });
    }

    /// Sidebar plegada en su raíl.
    pub(crate) fn studio_collapse_sidebar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_sidebar_visible(false, cx);
    }

    /// Ficha lateral abierta sobre una tarjeta de agente de la sidebar.
    pub(crate) fn studio_sidebar_peek(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.studio_peek(1, cx));
    }

    /// Panel derecho cerrado: solo su raíl.
    pub(crate) fn studio_close_dock(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.set_dock_visible(false, cx));
    }

    /// Explorador con el filtro escrito.
    pub(crate) fn studio_explorer_filter(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.right_dock.update(cx, |dock, cx| {
            dock.studio_explorer(
                |explorer, window, cx| explorer.studio_filter("ma", window, cx),
                window,
                cx,
            );
        });
    }

    /// Explorador con solo los archivos con cambios.
    pub(crate) fn studio_explorer_changes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.right_dock.update(cx, |dock, cx| {
            dock.studio_explorer(
                |explorer, window, cx| explorer.studio_changes(window, cx),
                window,
                cx,
            );
        });
    }

    /// Sección Git en un estado concreto.
    pub(crate) fn studio_git(
        &mut self,
        state: crate::git::StudioGit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.right_dock
            .update(cx, |dock, cx| dock.studio_git(state, window, cx));
    }

    /// Contenedores en `state`.
    pub(crate) fn studio_containers(
        &mut self,
        state: crate::containers::StudioContainers,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.right_dock
            .update(cx, |dock, cx| dock.studio_containers(state, window, cx));
    }

    /// Puertos en `state`.
    pub(crate) fn studio_ports(
        &mut self,
        state: crate::ports::StudioPorts,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.right_dock
            .update(cx, |dock, cx| dock.studio_ports(state, window, cx));
    }

    /// Ancho guardado del panel derecho.
    pub(crate) fn studio_dock_width(&mut self, width: Option<u16>, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.set_dock_width(width, cx));
    }

    /// Popover de notificaciones abierto con avisos de ejemplo.
    pub(crate) fn studio_notifications(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_seed_notices(true, cx));
        self.toggle_notifications(window, cx);
    }

    /// Pila de avisos flotantes plegada.
    pub(crate) fn studio_toasts(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_seed_notices(false, cx));
    }

    /// Pila de avisos desplegada, como con el ratón encima.
    pub(crate) fn studio_toasts_expanded(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.model
            .update(cx, |model, cx| model.studio_seed_notices(false, cx));
        self.toasts
            .update(cx, |toasts, cx| toasts.studio_expand(cx));
    }

    /// Abre el panel de ajustes (si no lo está) en una sección.
    pub(crate) fn studio_settings_section(
        &mut self,
        section: crate::settings::draft::SettingsSection,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_settings_at(section, window, cx);
    }

    /// Panel de ajustes en un estado concreto (cambios, búsqueda, editores…).
    pub(crate) fn studio_settings_state(
        &mut self,
        state: crate::settings::studio::StudioState,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_settings_at(
            crate::settings::draft::SettingsSection::default(),
            window,
            cx,
        );
        if let Some(super::Overlay::Settings { view, .. }) = &self.overlay {
            let view = view.clone();
            view.update(cx, |view, cx| view.studio_state(state, window, cx));
        }
    }

    /// Paleta abierta con la selección en su último elemento.
    pub(crate) fn studio_palette_last(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !matches!(self.overlay, Some(super::Overlay::Palette { .. })) {
            self.open_palette(window, cx);
        }
        // Como haría el teclado: con la paleta ya pintada una vez. El primer
        // frame aún no conoce el overflow de la lista y descartaría el scroll.
        if let Some(super::Overlay::Palette { view, .. }) = &self.overlay {
            let view = view.clone();
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |_, cx| {
                    view.update(cx, |view, cx| view.studio_select_last(cx));
                });
            });
        }
    }

    /// Tema y tamaño base.
    pub(crate) fn studio_appearance(
        &mut self,
        theme: &str,
        font_size: f32,
        cx: &mut Context<'_, Self>,
    ) {
        self.model.update(cx, |model, cx| {
            model.studio_appearance(theme, font_size, cx)
        });
    }

    /// Diálogo «Añadir proyecto WSL» con dos distros sobre carpetas falsas
    /// (sin lanzar `wsl.exe`).
    pub(crate) fn studio_wsl_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let distros = vec!["Ubuntu-24.04".to_owned(), "Debian".to_owned()];
        let source: std::sync::Arc<dyn crate::folder_browser::FolderSource> =
            std::sync::Arc::new(crate::studio::fixture::StudioFolders);
        let dialog =
            cx.new(|cx| crate::wsl_dialog::WslDialog::with_source(distros, source, window, cx));
        self.show_wsl_dialog(dialog, window, cx);
    }

    /// Diálogo «Añadir proyecto SSH» con los perfiles de muestra.
    pub(crate) fn studio_ssh_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.open_ssh_dialog(None, false, window, cx);
    }

    /// Diálogo SSH en el paso 2: explorando el primer perfil de muestra
    /// sobre carpetas falsas (sin lanzar `ssh`).
    pub(crate) fn studio_ssh_dialog_folders(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let model = self.model.read(cx);
        let hosts: Vec<crate::ssh_dialog::SshChoice> = model
            .ssh_profiles()
            .map(|profile| crate::ssh_dialog::SshChoice {
                id: profile.id.clone(),
                name: profile.name.clone(),
                detail: model.ssh_target_label(&profile.id).unwrap_or_default(),
            })
            .collect();
        let selected = hosts.first().map(|host| host.id.clone());
        let sources: crate::ssh_dialog::SourceFactory = std::rc::Rc::new(|_, _| {
            let source: std::sync::Arc<dyn crate::folder_browser::FolderSource> =
                std::sync::Arc::new(crate::studio::fixture::StudioFolders);
            Some(source)
        });
        let dialog = cx.new(|cx| {
            crate::ssh_dialog::SshDialog::new(hosts, selected.as_ref(), true, sources, window, cx)
        });
        self.show_ssh_dialog(dialog, window, cx);
    }

    /// Asistente de perfil SSH en el paso de origen.
    pub(crate) fn studio_ssh_wizard_origin(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_ssh_wizard(crate::ssh_wizard::StudioStep::Origin, window, cx);
    }

    /// Asistente de perfil SSH en el paso de conexión, con un host que no vale.
    pub(crate) fn studio_ssh_wizard_connection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_ssh_wizard(crate::ssh_wizard::StudioStep::ConnectionError, window, cx);
    }

    /// Asistente en el paso de conexión con fuente 12 (píldoras de paso).
    pub(crate) fn studio_ssh_wizard_font_12(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_appearance("One Dark", 12.0, cx);
        self.studio_ssh_wizard_connection(window, cx);
    }

    /// Asistente en el paso de conexión con fuente 17 (píldoras de paso).
    pub(crate) fn studio_ssh_wizard_font_17(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_appearance("One Dark", 17.0, cx);
        self.studio_ssh_wizard_connection(window, cx);
    }

    /// Asistente de perfil SSH en el paso de identidad (clave y nombre).
    pub(crate) fn studio_ssh_wizard_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_ssh_wizard(crate::ssh_wizard::StudioStep::Identity, window, cx);
    }

    /// Asistente de perfil SSH en el resumen.
    pub(crate) fn studio_ssh_wizard_summary(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_ssh_wizard(crate::ssh_wizard::StudioStep::Summary, window, cx);
    }

    fn studio_ssh_wizard(
        &mut self,
        step: crate::ssh_wizard::StudioStep,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_ssh_wizard(false, window, cx);
        if let Some(super::Overlay::SshWizard { view, .. }) = &self.overlay {
            let hosts = crate::studio::SSH_CONFIG_HOSTS
                .iter()
                .map(|host| (*host).to_owned())
                .collect();
            view.update(cx, |wizard, cx| {
                wizard.studio_preset(step, hosts, window, cx)
            });
        }
    }

    /// Modal de login con la contraseña del host.
    pub(crate) fn studio_askpass_password(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_askpass("deploy@prod's password: ", window, cx);
    }

    /// Modal de login con la passphrase de la clave.
    pub(crate) fn studio_askpass_passphrase(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_askpass(
            "Enter passphrase for key 'C:\\Users\\demo/.ssh/id_ed25519': ",
            window,
            cx,
        );
    }

    /// Modal de confirmación de un host desconocido.
    pub(crate) fn studio_askpass_host_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.studio_askpass(
            "The authenticity of host 'prod (10.0.4.12)' can't be established.\n\
             ED25519 key fingerprint is SHA256:Q2n0b8v1mXl3c9TzF4kYp7rW6sJd5eHa1uGi0oNvBqE.\n\
             Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
            window,
            cx,
        );
    }

    fn studio_askpass(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let tag = self
            .model
            .read(cx)
            .workspace
            .focused()
            .tab
            .map_or(0, |tab| tab.get());
        let request = axf_askpass::AskpassRequest::preview(tag, prompt);
        let dialog = cx.new(|cx| {
            crate::askpass_dialog::AskpassDialog::new(request, Some("prod".to_owned()), window, cx)
        });
        let subscription = cx.subscribe_in(&dialog, window, |this, _, _, _, cx| {
            this.askpass = None;
            cx.notify();
        });
        self.askpass = Some((dialog, subscription));
        cx.notify();
    }

    /// Panel vacío junto a otro con pestañas.
    pub(crate) fn studio_empty_pane(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_empty_pane(window, cx));
    }

    /// Mueve la selección de la bienvenida con el teclado real.
    pub(crate) fn studio_welcome_keys(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_close_all(window, cx));
        press(&["down", "left", "down"], window, cx);
    }

    /// Abre con el teclado la acción principal de la bienvenida.
    pub(crate) fn studio_welcome_open(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_close_all(window, cx));
        press(&["home", "enter"], window, cx);
    }

    /// Sin proyectos: bienvenida de la primera vez.
    pub(crate) fn studio_no_projects(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_remove_projects(window, cx));
    }

    /// Cierra todas las pestañas.
    pub(crate) fn studio_close_all(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_close_all(window, cx));
    }
}

/// Pulsa teclas como si vinieran del teclado, tras el frame actual.
fn press(keys: &'static [&'static str], window: &mut Window, cx: &mut Context<'_, WorkspaceView>) {
    window.defer(cx, move |window, cx| {
        for key in keys {
            if let Ok(keystroke) = axf_ui::gpui::Keystroke::parse(key) {
                window.dispatch_keystroke(keystroke, cx);
            }
        }
    });
}
