//! Editor de perfil dentro de su tarjeta: nombre, comando e icono elegible.

use axf_config::{Profile, ProfileId};
use axf_ui::components::{Button, Icon, IconSize};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::draft::changes::{ListKind, Target};
use super::draft::form::{FormError, FormField, ProfileForm};
use super::fields::{active_fill, error_of, input, labelled};
use super::items::item_icon;
use super::{Editor, SettingsView};
use crate::icon_ids;

/// Iconos del selector (ids de config).
const ICONS: [&str; 15] = [
    "ui/terminal-2",
    "brand/powershell",
    "brand/bash",
    "brand/zsh",
    "brand/fish",
    "brand/nushell",
    "brand/ubuntu",
    "brand/debian",
    "brand/linux",
    "ui/server",
    "brand/claude",
    "brand/opencode",
    "brand/openai",
    "brand/copilot",
    "brand/gemini",
];

/// Perfil en edición.
pub(super) struct ProfileEditor {
    /// `None` al crear uno nuevo.
    pub(super) original: Option<ProfileId>,
    name: Entity<InputState>,
    command: Entity<InputState>,
    icon: Option<String>,
    error: Option<FormError>,
}

impl SettingsView {
    /// Abre el editor vacío (`None`) o con un perfil.
    pub(super) fn open_profile_editor(
        &mut self,
        profile: Option<&Profile>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let form = profile.map(ProfileForm::from_profile).unwrap_or_default();
        let name = self.editor_input("Nombre visible", form.name, window, cx);
        let command = self.editor_input("pwsh -NoLogo", form.command, window, cx);
        name.update(cx, |state, cx| state.focus(window, cx));
        self.editor = Some(Editor::Profile(ProfileEditor {
            original: profile.map(|profile| profile.id.clone()),
            name,
            command,
            icon: form.icon,
            error: None,
        }));
        cx.notify();
    }

    /// Campo de un editor: Enter aplica.
    pub(super) fn editor_input(
        &self,
        placeholder: &'static str,
        value: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(value)
        });
        cx.subscribe_in(&state, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.apply_editor(window, cx);
            }
            cx.notify();
        })
        .detach();
        state
    }

    /// Pasa el formulario abierto al borrador, o enseña qué falta.
    pub(super) fn apply_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = match &self.editor {
            Some(Editor::Profile(_)) => self.apply_profile(cx),
            Some(Editor::Rule(_)) => self.apply_rule(window, cx),
            None => return,
        };
        if let Some(target) = target {
            self.close_editor(window, cx);
            self.highlight(target, window, cx);
        }
        cx.notify();
    }

    fn apply_profile(&mut self, cx: &mut Context<'_, Self>) -> Option<Target> {
        let Some(Editor::Profile(editor)) = &mut self.editor else {
            return None;
        };
        let form = ProfileForm {
            name: editor.name.read(cx).value().to_string(),
            command: editor.command.read(cx).value().to_string(),
            icon: editor.icon.clone(),
        };
        match self.draft.save_profile(editor.original.as_ref(), &form) {
            Ok(id) => Some(Target::Profile(id.to_string())),
            Err(error) => {
                editor.error = Some(error);
                None
            }
        }
    }

    /// Formulario abierto.
    pub(super) fn render_editor(
        &self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (fields, error) = match self.editor.as_ref()? {
            Editor::Profile(editor) => (profile_fields(editor, window, cx), editor.error.as_ref()),
            Editor::Rule(editor) => (self.rule_fields(editor, window, cx), editor.error.as_ref()),
        };
        let general = error
            .filter(|error| error.field.is_none())
            .map(|error| error.message.clone());
        Some(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_md())
                .px(metrics.spacing_md())
                .pt(metrics.spacing_xs())
                .pb(metrics.spacing_md())
                .children(fields)
                .when_some(general, |this, message| {
                    this.child(
                        div()
                            .text_size(metrics.text_sm())
                            .text_color(ui.danger)
                            .child(message),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(metrics.spacing_sm())
                        .child(
                            Button::new("settings-editor-cancel", "Cancelar")
                                .small()
                                .ghost()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_editor(window, cx);
                                })),
                        )
                        .child(
                            Button::new("settings-editor-apply", "Aplicar")
                                .small()
                                .primary()
                                .shortcut("Enter")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Tarjeta del elemento nuevo que se está creando.
    pub(super) fn render_new_item(
        &self,
        kind: ListKind,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let editor = self
            .editor
            .as_ref()
            .filter(|editor| editor.is(kind, None))?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (icon, title) = match editor {
            Editor::Profile(editor) => (icon_ids::profile(editor.icon.as_deref()), "Nuevo perfil"),
            Editor::Rule(_) => (icons::FILE, "Nueva regla"),
        };
        Some(
            div()
                .rounded(metrics.radius_lg())
                .bg(active_fill(ui))
                .border_1()
                .border_color(ui.accent_muted)
                .shadow(vec![metrics.focus_glow(ui.glow)])
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_sm())
                        .p(metrics.spacing_sm())
                        .child(item_icon(icon, cx))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
                )
                .children(self.render_editor(window, cx))
                .into_any_element(),
        )
    }
}

fn profile_fields(
    editor: &ProfileEditor,
    window: &Window,
    cx: &mut Context<'_, SettingsView>,
) -> Vec<AnyElement> {
    let error = editor.error.as_ref();
    let name = error_of(error, FormField::Name);
    let command = error_of(error, FormField::Command);
    vec![
        labelled(
            "Nombre",
            input(&editor.name, "Nombre", false, name.is_some(), window, cx),
            None,
            name,
            cx,
        ),
        labelled(
            "Comando",
            input(
                &editor.command,
                "Comando",
                true,
                command.is_some(),
                window,
                cx,
            ),
            Some("Ejecutable y argumentos, sin shell intermedio"),
            command,
            cx,
        ),
        labelled("Icono", icon_picker(editor, cx), None, None, cx),
    ]
}

/// Iconos disponibles; uno puesto a mano en `config.toml` sale el primero.
fn icon_picker(editor: &ProfileEditor, cx: &mut Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let current = icon_ids::profile(editor.icon.as_deref());
    let custom = editor.icon.as_deref().filter(|_| {
        ICONS
            .iter()
            .all(|id| icon_ids::profile(Some(id)) != current)
    });
    div()
        .flex()
        .flex_wrap()
        .gap(metrics.spacing_xs())
        .children(
            custom
                .into_iter()
                .chain(ICONS)
                .enumerate()
                .map(|(index, id)| {
                    let path = icon_ids::profile(Some(id));
                    let on = path == current;
                    let id = id.to_owned();
                    div()
                        .id(("settings-profile-icon", index))
                        .size(metrics.control_height_md())
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(metrics.radius_md())
                        .border_1()
                        .border_color(if on { ui.accent_muted } else { ui.divider })
                        .when(on, |this| this.bg(ui.accent_soft))
                        .when(!on, |this| this.hover(|this| this.bg(ui.ghost_hover)))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(Editor::Profile(editor)) = &mut this.editor {
                                editor.icon = Some(id.clone());
                                cx.notify();
                            }
                        }))
                        .child(
                            Icon::new(path)
                                .size(IconSize::Md)
                                .color(axf_ui::brand::icon_color(path, ui.muted)),
                        )
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_of_the_picker_exists() {
        for id in ICONS {
            assert!(icons::by_id(id).is_some(), "{id}");
        }
    }
}
