//! Sección Perfiles: lista con acciones por fila y editor en línea para
//! crear o modificar un perfil.

use axf_config::{Profile, ProfileId};
use axf_ui::components::{
    Button, ControlSize, IconButton, IconSize, Pill, ProfileIcon, ProfileIconSource, TextField,
    Tone,
};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::controls::{error, hint, section_title};
use super::draft::ProfileForm;
use super::{Confirm, SettingsView};
use crate::ssh_wizard::{SshWizard, SshWizardEvent};

/// Acción de un botón de fila.
type RowAction = Box<dyn Fn(&mut SettingsView, &mut Window, &mut Context<'_, SettingsView>)>;

/// Perfil en edición.
pub(super) struct ProfileEditor {
    /// `None` al crear uno nuevo.
    original: Option<ProfileId>,
    name: Entity<InputState>,
    command: Entity<InputState>,
    icon: Entity<InputState>,
    error: Option<String>,
}

impl SettingsView {
    /// Abre el editor vacío (`None`) o con un perfil.
    fn open_editor(
        &mut self,
        profile: Option<&Profile>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let input = |placeholder: &'static str,
                     value: String,
                     window: &mut Window,
                     cx: &mut Context<'_, Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let name = input(
            "Nombre visible",
            profile.map(|p| p.name.clone()).unwrap_or_default(),
            window,
            cx,
        );
        let command = input(
            "Ejecutable y argumentos, p. ej. pwsh -NoLogo",
            profile.map(|p| p.command.clone()).unwrap_or_default(),
            window,
            cx,
        );
        let icon = input(
            "Icono opcional, p. ej. brand/powershell",
            profile.and_then(|p| p.icon.clone()).unwrap_or_default(),
            window,
            cx,
        );
        for state in [&name, &command, &icon] {
            cx.subscribe_in(state, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_editor(window, cx);
                }
            })
            .detach();
        }
        name.update(cx, |state, cx| state.focus(window, cx));
        self.editor = Some(ProfileEditor {
            original: profile.map(|p| p.id.clone()),
            name,
            command,
            icon,
            error: None,
        });
        self.profile_error = None;
        cx.notify();
    }

    fn apply_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = &self.editor else {
            return;
        };
        let form = ProfileForm {
            name: editor.name.read(cx).value().to_string(),
            command: editor.command.read(cx).value().to_string(),
            icon: Some(editor.icon.read(cx).value().to_string()),
        };
        let original = editor.original.clone();
        match self.draft.save_profile(original.as_ref(), &form) {
            Ok(_) => self.close_editor(window, cx),
            Err(message) => {
                if let Some(editor) = &mut self.editor {
                    editor.error = Some(message);
                }
            }
        }
        cx.notify();
    }

    /// Cierra el editor y devuelve el foco al panel para que Esc y Ctrl+S
    /// sigan llegando.
    pub(super) fn close_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.editor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn profile_action(&mut self, result: Result<(), String>, cx: &mut Context<'_, Self>) {
        self.profile_error = result.err();
        cx.notify();
    }

    /// Borra tras la confirmación del pie.
    pub(super) fn delete_profile(&mut self, id: &ProfileId, cx: &mut Context<'_, Self>) {
        let result = self.draft.delete_profile(id);
        self.profile_action(result, cx);
    }

    pub(super) fn render_profiles(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let config = self.draft.config().clone();
        let count = config.profiles.len();
        let rows: Vec<AnyElement> = config
            .profiles
            .iter()
            .enumerate()
            .map(|(index, profile)| {
                let is_default = profile.id == config.terminal.default_profile;
                self.profile_row(index, count, profile, is_default, cx)
            })
            .collect();
        let editor = self.render_editor(cx);
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Perfiles",
                "Cada perfil es una línea de comando sin shell intermedio. El primero de la \
                 lista no es especial: el predeterminado se marca aparte. Los perfiles SSH se \
                 crean con el asistente y sirven para varios proyectos; la contraseña o la \
                 passphrase se pide en un modal al conectar y nunca se guarda.",
                cx,
            ))
            .when_some(self.profile_error.clone(), |this, message| {
                this.child(error(message, cx))
            })
            .when_some(editor, |this, editor| this.child(editor))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .gap(metrics.spacing_sm())
                    .pt(metrics.spacing_md())
                    .child(
                        Button::new("settings-profile-new", "Nuevo perfil")
                            .icon(icons::PLUS)
                            .disabled(self.editor.is_some())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_editor(None, window, cx);
                            })),
                    )
                    .child(
                        Button::new("settings-profile-new-ssh", "Nuevo perfil SSH…")
                            .icon(icons::SERVER)
                            .disabled(self.editor.is_some())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_ssh_wizard(None, window, cx);
                            })),
                    ),
            )
            .child(hint(
                "Las pestañas abiertas conservan su perfil; los cambios se aplican al \
                 reiniciarlas.",
                cx,
            ))
            .into_any_element()
    }

    /// Asistente de perfil SSH sobre el panel: nuevo (`None`) o edición.
    /// El resultado va al borrador y se guarda con el resto de ajustes.
    fn open_ssh_wizard(
        &mut self,
        profile: Option<Profile>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let config = self.draft.config().clone();
        let wizard = cx.new(|cx| match profile {
            Some(profile) => SshWizard::edit(config, profile, window, cx),
            None => SshWizard::new(config, window, cx),
        });
        let subscription = cx.subscribe_in(&wizard, window, |this, _, event, window, cx| {
            if let SshWizardEvent::Save(profile) = event {
                let result = this.draft.upsert_profile(profile.clone()).map(|_| ());
                this.profile_action(result, cx);
            }
            this.ssh_wizard = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.ssh_wizard = Some((wizard, subscription));
        cx.notify();
    }

    fn profile_row(
        &self,
        index: usize,
        count: usize,
        profile: &Profile,
        is_default: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let icon = crate::icon_ids::profile(profile.icon.as_deref());
        let id = profile.id.clone();
        let action = |name: &'static str,
                      icon: &'static str,
                      tooltip: &'static str,
                      disabled: bool,
                      cx: &mut Context<'_, Self>,
                      run: RowAction| {
            IconButton::new(format!("settings-profile-{name}-{index}"), icon)
                .size(ControlSize::Xs)
                .tooltip(tooltip)
                .aria_label(tooltip)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)))
        };
        let (a, b, c, d, e, f) = (
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id,
        );
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(ui.border.opacity(0.5))
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(icon))
                    .size(IconSize::Md)
                    .color(axf_ui::brand::icon_color(icon, ui.muted)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_xs())
                            .child(
                                div()
                                    .text_size(metrics.text_md())
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(profile.name.clone()),
                            )
                            .when(is_default, |this| {
                                this.child(Pill::new("Predeterminado", Tone::Accent))
                            }),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(metrics.text_xs())
                            .text_color(ui.subtle)
                            .child(match &profile.ssh {
                                Some(target) => format!("SSH · {}", target.label()),
                                None => profile.command.clone(),
                            }),
                    ),
            )
            .child(action(
                "default",
                icons::CIRCLE_CHECK,
                "Usar como predeterminado",
                is_default,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.set_default_profile(&a);
                    this.profile_action(Ok(()), cx);
                }),
            ))
            .child(action(
                "up",
                icons::CHEVRON_UP,
                "Subir",
                index == 0,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.move_profile(&b, -1);
                    this.profile_action(Ok(()), cx);
                }),
            ))
            .child(action(
                "down",
                icons::CHEVRON_DOWN,
                "Bajar",
                index + 1 == count,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.move_profile(&c, 1);
                    this.profile_action(Ok(()), cx);
                }),
            ))
            .child(action(
                "edit",
                icons::RENAME,
                "Editar",
                self.editor.is_some(),
                cx,
                Box::new(move |this, window, cx| {
                    let profile = this.draft.config().profile(&d).cloned();
                    match profile {
                        Some(profile) if profile.is_ssh() => {
                            this.open_ssh_wizard(Some(profile), window, cx);
                        }
                        profile => this.open_editor(profile.as_ref(), window, cx),
                    }
                }),
            ))
            .child(action(
                "duplicate",
                icons::DUPLICATE,
                "Duplicar",
                false,
                cx,
                Box::new(move |this, _, cx| {
                    let result = this.draft.duplicate_profile(&e).map(|_| ());
                    this.profile_action(result, cx);
                }),
            ))
            .child(action(
                "delete",
                icons::CLOSE,
                "Borrar",
                is_default || count == 1,
                cx,
                Box::new(move |this, _, cx| {
                    this.confirm = Some(Confirm::DeleteProfile(f.clone()));
                    cx.notify();
                }),
            ))
            .into_any_element()
    }

    fn render_editor(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let title = if editor.original.is_some() {
            "Editar perfil"
        } else {
            "Nuevo perfil"
        };
        let field = |label: &'static str, state: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xxs())
                .child(
                    div()
                        .text_size(metrics.text_xs())
                        .text_color(ui.muted)
                        .child(label),
                )
                .child(TextField::new(state.clone()).aria_label(label).full_width())
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_sm())
                .mb(metrics.spacing_md())
                .p(metrics.spacing_md())
                .rounded(metrics.radius_md())
                .border_1()
                .border_color(ui.accent_muted)
                .bg(ui.surface)
                .child(
                    div()
                        .text_size(metrics.text_md())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(field("Nombre", &editor.name))
                .child(field("Comando", &editor.command))
                .child(field("Icono", &editor.icon))
                .when_some(editor.error.clone(), |this, message| {
                    this.child(error(message, cx))
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(metrics.spacing_sm())
                        .child(
                            Button::new("settings-profile-cancel", "Cancelar")
                                .ghost()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_editor(window, cx);
                                })),
                        )
                        .child(
                            Button::new("settings-profile-apply", "Aplicar")
                                .primary()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
}
