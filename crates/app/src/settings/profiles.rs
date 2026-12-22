//! Sección Perfiles: tarjetas ordenables y altas (con comando o con el
//! asistente SSH).

use axf_config::{Profile, ProfileId};
use axf_ui::components::{Button, Icon, IconSize, Pill, Tone};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Styled as _,
    Window, div,
};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::draft::changes::{ListKind, Target};
use super::items::{Item, item_icon};
use super::rows::group_header;
use crate::icon_ids;
use crate::ssh_wizard::{SshWizard, SshWizardEvent};

impl SettingsView {
    pub(super) fn render_profiles(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let config = self.draft.config().clone();
        let count = config.profiles.len();
        let mut cards: Vec<AnyElement> = self
            .render_new_item(ListKind::Profiles, window, cx)
            .into_iter()
            .collect();
        for (index, profile) in config.profiles.iter().enumerate() {
            let is_default = profile.id == config.terminal.default_profile;
            let item = Item {
                kind: ListKind::Profiles,
                id: profile.id.to_string(),
                index,
                count,
                title: profile.name.clone().into(),
                icon: icon_ids::profile(profile.icon.as_deref()),
                is_default,
                body: self.profile_body(profile, is_default, cx),
            };
            cards.push(self.item_card(item, window, cx));
        }
        let editing = self.editor.is_some();
        let buttons = [
            Button::new("settings-profile-new-ssh", "Perfil SSH…")
                .xsmall()
                .ghost()
                .icon(icons::SERVER)
                .disabled(editing)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_ssh_wizard(None, window, cx);
                }))
                .into_any_element(),
            Button::new("settings-profile-new", "Nuevo perfil")
                .xsmall()
                .secondary()
                .icon(icons::PLUS)
                .disabled(editing)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_profile_editor(None, window, cx);
                }))
                .into_any_element(),
        ];
        let title = if count == 1 {
            "1 perfil".to_owned()
        } else {
            format!("{count} perfiles")
        };
        let list = div()
            .child(group_header(title, buttons, cx))
            .child(self.item_list("settings-profiles", cards, cx))
            .into_any_element();
        let note = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_xs())
            .text_size(metrics.text_xs())
            .text_color(ui.subtle)
            .child(
                Icon::new(icons::INFO_CIRCLE)
                    .size(IconSize::Sm)
                    .color(ui.subtle),
            )
            .child(div().flex_1().min_w_0().child(
                "La contraseña o la passphrase de un perfil SSH se pide al conectar y nunca se \
                 guarda.",
            ))
            .into_any_element();
        vec![list, note]
    }

    fn profile_body(
        &self,
        profile: &Profile,
        is_default: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let changed = self.draft.base().profile(&profile.id) != Some(profile);
        let detail = match &profile.ssh {
            Some(target) => target.label(),
            None => profile.command.clone(),
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .child(item_icon(icon_ids::profile(profile.icon.as_deref()), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_sm())
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(profile.name.clone()),
                            )
                            .when(is_default, |this| {
                                this.child(Pill::new("Predeterminado", Tone::Accent))
                            })
                            .when(profile.is_ssh(), |this| {
                                this.child(Pill::new("SSH", Tone::Neutral))
                            })
                            .when(changed, |this| this.child(Self::changed_dot(cx))),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(theme::state(cx).fonts.mono.clone())
                            .text_size(metrics.text_xs())
                            .text_color(ui.subtle)
                            .child(detail),
                    ),
            )
            .into_any_element()
    }

    /// Edita un perfil: el formulario, o el asistente si es SSH.
    pub(super) fn edit_profile(
        &mut self,
        id: &ProfileId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match self.draft.config().profile(id).cloned() {
            Some(profile) if profile.is_ssh() => self.open_ssh_wizard(Some(profile), window, cx),
            Some(profile) => self.open_profile_editor(Some(&profile), window, cx),
            None => {}
        }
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
            this.ssh_wizard = None;
            window.focus(&this.focus, cx);
            if let SshWizardEvent::Save(profile) = event {
                match this.draft.upsert_profile(profile.clone()) {
                    Ok(id) => this.highlight(Target::Profile(id.to_string()), window, cx),
                    Err(message) => this.report(Err(message), cx),
                }
            }
            cx.notify();
        });
        self.ssh_wizard = Some((wizard, subscription));
        cx.notify();
    }
}
