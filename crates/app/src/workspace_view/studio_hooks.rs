//! Ganchos de Studio sobre la vista raíz (solo con la feature `studio`).

use axf_ui::gpui::{Context, Window};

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
    pub(crate) fn studio_reset(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.overlay = None;
        self.notifications = None;
        self.set_sidebar_visible(true, cx);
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

    /// Sidebar plegada en su raíl.
    pub(crate) fn studio_collapse_sidebar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_sidebar_visible(false, cx);
    }

    /// Panel derecho cerrado: solo su raíl.
    pub(crate) fn studio_close_dock(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.set_dock_visible(false, cx));
    }

    /// Popover de notificaciones abierto con avisos de ejemplo.
    pub(crate) fn studio_notifications(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_seed_notices(cx));
        self.toggle_notifications(window, cx);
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

    /// Cierra todas las pestañas.
    pub(crate) fn studio_close_all(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.model
            .update(cx, |model, cx| model.studio_close_all(window, cx));
    }
}
