//! Estados del panel para Studio (solo con la feature `studio`).

use axf_ui::gpui::{App, Context, Keystroke, Window};

use super::draft::SettingsSection;
use super::{Editor, SettingsView};

/// Estado que se captura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StudioState {
    /// Varios cambios pendientes con la lista abierta.
    Changes,
    /// Resultados de búsqueda.
    Search,
    /// Búsqueda sin resultados.
    SearchEmpty,
    /// Desplegable de fuente abierto y filtrado por su buscador.
    FontPicker,
    /// Editor de perfil desplegado.
    ProfileEditor,
    /// Editor de regla con un error de campo.
    RuleEditor,
    /// Captura de un atajo ya ocupado.
    ShortcutClash,
    /// Confirmación de restaurar.
    Confirm,
    /// Salto a una fila del final de la sección, resaltada.
    Reveal,
}

fn press(key: &'static str, window: &mut Window, cx: &mut App) {
    if let Ok(key) = Keystroke::parse(key) {
        window.dispatch_keystroke(key, cx);
    }
}

impl SettingsView {
    pub(crate) fn studio_state(
        &mut self,
        state: StudioState,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match state {
            StudioState::Changes => {
                self.show_section(SettingsSection::Terminal, cx);
                self.draft.set_scrollback(20_000.0);
                self.draft.set_cursor_style(axf_config::CursorStyle::Bar);
                self.draft.set_font_ligatures(false);
                self.draft.set_agents_enabled(false);
                self.draft.reassign("tab.new", "ctrl-shift-w").ok();
                self.sync_controls(window, cx);
                self.changes_open = true;
            }
            StudioState::Search => self.studio_query("cursor", window, cx),
            StudioState::SearchEmpty => self.studio_query("zepelín", window, cx),
            StudioState::FontPicker => {
                self.show_section(SettingsSection::Terminal, cx);
                let select = self.term_font.clone();
                // Con teclas reales y un frame entre medias, como el usuario.
                window.on_next_frame(move |window, cx| {
                    select.update(cx, |state, cx| state.focus(window, cx));
                    window.on_next_frame(|window, cx| {
                        press("enter", window, cx);
                        window.on_next_frame(|window, cx| {
                            for key in ["c", "o", "n", "s"] {
                                press(key, window, cx);
                            }
                        });
                    });
                });
            }
            StudioState::ProfileEditor => {
                self.show_section(SettingsSection::Profiles, cx);
                let profile = self.draft.config().profiles.first().cloned();
                self.open_profile_editor(profile.as_ref(), window, cx);
            }
            StudioState::RuleEditor => {
                self.show_section(SettingsSection::Files, cx);
                if let Some(rule) = axf_files::builtin_rules().first()
                    && let Ok(id) = self.draft.copy_rule(rule, " (prod)")
                {
                    self.edit_rule(&id, window, cx);
                    if let Some(Editor::Rule(_)) = self.editor {
                        self.highlight(super::draft::changes::Target::Rule(id), window, cx);
                    }
                }
            }
            StudioState::ShortcutClash => {
                self.show_section(SettingsSection::Shortcuts, cx);
                self.begin_capture("tab.new", cx);
                self.clash = self.draft.set_binding("tab.new", "ctrl-shift-w").err();
            }
            StudioState::Confirm => self.confirm = Some(super::Confirm::RestoreDefaults),
            StudioState::Reveal => self.go_to(
                SettingsSection::Terminal,
                Some(super::draft::changes::Target::Setting(
                    "terminal.inline_images",
                )),
                window,
                cx,
            ),
        }
        cx.notify();
    }

    fn studio_query(
        &mut self,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.query.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
    }
}
