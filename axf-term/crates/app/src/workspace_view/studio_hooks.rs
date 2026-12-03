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
        self.model.update(cx, |model, cx| {
            model.studio_clear_notices(cx);
            model.set_preview(None, cx);
        });
        cx.notify();
    }

    /// Abre el panel de ajustes (si no lo está) en una sección.
    pub(crate) fn studio_settings_section(
        &mut self,
        section: crate::settings::draft::SettingsSection,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !matches!(self.overlay, Some(super::Overlay::Settings { .. })) {
            self.open_settings(window, cx);
        }
        if let Some(super::Overlay::Settings { view, .. }) = &self.overlay {
            view.update(cx, |view, cx| view.studio_section(section, cx));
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
