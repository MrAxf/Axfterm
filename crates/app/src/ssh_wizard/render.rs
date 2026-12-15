//! Pintado del asistente: cabecera con la barra de pasos, el control del
//! paso actual y la botonera.

use axf_ui::components::{
    Button, ControlSize, Icon, IconSize, ListRow, SurfaceExt as _, TextField,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::steps::{self, Step};
use super::{ConfigHosts, SshWizard, SshWizardEvent};
use crate::actions::{SSH_WIZARD_CONTEXT, ssh_wizard as nav};

impl SshWizard {
    fn render_origin(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let this = cx.entity().downgrade();
        let row = |index: usize, label: String, detail: &'static str, icon: &'static str| {
            let this = this.clone();
            ListRow::new(SharedString::from(format!("ssh-origin-{index}")), label)
                .icon(icon)
                .detail(detail)
                .selected(index == self.origin_cursor)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| {
                        this.origin_cursor = index;
                        this.advance(window, cx);
                    })
                    .ok();
                })
                .into_any_element()
        };
        let mut rows = vec![row(
            0,
            "Escribir a mano".to_owned(),
            "Host, usuario, puerto y clave",
            icons::RENAME,
        )];
        let note = match &self.hosts {
            ConfigHosts::Loading => Some("Leyendo ~/.ssh/config…"),
            ConfigHosts::Ready(hosts) if hosts.is_empty() => {
                Some("No hay hosts concretos en ~/.ssh/config.")
            }
            ConfigHosts::Ready(hosts) => {
                rows.extend(hosts.iter().enumerate().map(|(index, host)| {
                    row(index + 1, host.clone(), "~/.ssh/config", icons::SERVER)
                }));
                None
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .child(
                div()
                    .id("ssh-origin-list")
                    .flex()
                    .flex_col()
                    .max_h(metrics.dialog_list_max_height())
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows),
            )
            .when_some(note, |this, note| {
                this.child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.muted)
                        .child(note),
                )
            })
            .into_any_element()
    }

    fn render_field(&self, step: Step, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let Some(input) = self.input_of(step).cloned() else {
            return div().into_any_element();
        };
        let icon = match step {
            Step::User => icons::USER,
            Step::Identity => icons::KEY,
            Step::Name => icons::RENAME,
            _ => icons::SERVER,
        };
        let field = TextField::new(input)
            .size(ControlSize::Md)
            .aria_label(step.title())
            .prefix_icon(icon)
            .full_width();
        if step != Step::Identity {
            return field.into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .child(div().flex_1().min_w_0().child(field))
            .child(
                Button::new("ssh-identity-pick", "Elegir…")
                    .secondary()
                    .on_click(cx.listener(|this, _, window, cx| this.pick_identity(window, cx))),
            )
            .into_any_element()
    }

    fn render_summary(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let fields = self.fields(cx);
        let target = steps::target(&fields);
        let none = "—".to_owned();
        let rows = [
            ("Nombre", fields.name.trim().to_owned()),
            ("Host", target.host.clone()),
            (
                "Usuario",
                target.user.clone().unwrap_or_else(|| none.clone()),
            ),
            (
                "Puerto",
                target.port.map_or_else(
                    || "22 (o ~/.ssh/config)".to_owned(),
                    |port| port.to_string(),
                ),
            ),
            ("Clave", target.identity.clone().unwrap_or(none)),
        ];
        let label_width = metrics.control_height_sm() * 3.0;
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .children(rows.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .gap(metrics.spacing_sm())
                    .text_size(metrics.palette_detail_size())
                    .child(
                        div()
                            .w(label_width)
                            .flex_none()
                            .text_color(ui.muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(ui.text)
                            .child(value),
                    )
            }))
            .child(
                div()
                    .mt(metrics.spacing_xs())
                    .px(metrics.spacing_sm())
                    .py(metrics.spacing_xs())
                    .rounded(metrics.radius_md())
                    .bg(ui.background.opacity(0.5))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(mono)
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.muted)
                    .child(target.command(&self.config.ssh.binary)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .text_size(metrics.palette_meta_size())
                    .text_color(ui.subtle)
                    .child(Icon::new(icons::KEY).size(IconSize::Xs).color(ui.subtle))
                    .child("Contraseñas y passphrases se piden al conectar y nunca se guardan."),
            )
            .into_any_element()
    }
}

impl Render for SshWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let step = self.step;
        let content = match step {
            Step::Origin => self.render_origin(cx),
            Step::Summary => self.render_summary(cx),
            step => self.render_field(step, cx),
        };
        let first = if self.editing.is_some() {
            Step::Host
        } else {
            Step::Origin
        };
        let shown: Vec<Step> = Step::ALL
            .into_iter()
            .filter(|candidate| candidate.index() >= first.index())
            .collect();
        let current = shown
            .iter()
            .position(|candidate| *candidate == step)
            .unwrap_or(0);
        let progress = format!("Paso {}/{} · {}", current + 1, shown.len(), step.title());
        // Barra de pasos: hechos y actual en acento, pendientes en borde.
        let strip = (0..shown.len()).map(|index| {
            div()
                .flex_1()
                .h(metrics.hairline() * 3.0)
                .rounded(metrics.radius_full())
                .bg(if index <= current {
                    ui.accent
                } else {
                    ui.border
                })
        });
        let title = if self.editing.is_some() {
            "Editar perfil SSH"
        } else {
            "Nuevo perfil SSH"
        };
        let divider = ui.border.opacity(0.6);
        let saving = self.saving;
        div()
            .id("ssh-wizard")
            .key_context(SSH_WIZARD_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_choice(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_choice(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Advance, window, cx| this.advance(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Confirm, window, cx| this.confirm(window, cx)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width_sm())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_sm())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_sm())
                            .child(Icon::new(icons::SERVER).size(IconSize::Md).color(ui.accent))
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(ui.text)
                                    .text_size(metrics.palette_label_size())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            ),
                    )
                    .child(div().flex().gap(metrics.spacing_xxs()).children(strip))
                    .child(
                        div()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.text)
                            .child(progress),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child(step.hint()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .px(metrics.spacing_md())
                    .pb(metrics.spacing_md())
                    .child(content)
                    .when_some(self.error.clone(), |this, error| {
                        this.child(
                            div()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.danger)
                                .child(error),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .py(metrics.spacing_sm())
                    .border_t_1()
                    .border_color(divider)
                    .bg(ui.background.opacity(0.35))
                    .child(
                        Button::new("ssh-wizard-cancel", "Cancelar")
                            .ghost()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SshWizardEvent::Cancel))),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("ssh-wizard-back", "Atrás")
                            .ghost()
                            .shortcut("escape")
                            .disabled(step == first)
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    )
                    .map(|this| {
                        if step == Step::Summary {
                            this.child(
                                Button::new("ssh-wizard-save", "Guardar perfil")
                                    .primary()
                                    .shortcut("enter")
                                    .disabled(saving)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.confirm(window, cx)),
                                    ),
                            )
                        } else {
                            this.child(
                                Button::new("ssh-wizard-next", "Siguiente")
                                    .secondary()
                                    .shortcut("enter")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.advance(window, cx)),
                                    ),
                            )
                        }
                    }),
            )
    }
}
