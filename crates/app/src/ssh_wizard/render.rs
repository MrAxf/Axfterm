//! Pintado del asistente: cabecera con insignia, pasos en píldora, el
//! contenido del paso (tarjetas de origen, campos o resumen) y la botonera.

use axf_ui::components::{Button, ControlSize, Icon, IconSize, SurfaceExt as _, TextField};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::steps::{self, Field, Step};
use super::{ConfigHosts, SshWizard, SshWizardEvent};
use crate::actions::{SSH_WIZARD_CONTEXT, ssh_wizard as nav};
use crate::dialog_frame::{self as frame, Card, OnClick, StepState, key_hint as hint};

/// Icono de cada campo (tabla: el dominio está en `steps`, el dibujo aquí).
const FIELD_ICONS: [(Field, &str); 5] = [
    (Field::Host, icons::SERVER),
    (Field::User, icons::USER),
    (Field::Port, icons::PLUG_CONNECTED),
    (Field::Identity, icons::KEY),
    (Field::Name, icons::TYPOGRAPHY),
];

fn field_icon(field: Field) -> &'static str {
    FIELD_ICONS
        .iter()
        .find(|(candidate, _)| *candidate == field)
        .map_or(icons::SERVER, |(_, icon)| icon)
}

impl SshWizard {
    /// «1 Origen › 2 Conexión › 3 Identidad › 4 Resumen»; los hechos vuelven
    /// a su paso al pulsarlos.
    fn render_steps(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let first = self.first_step();
        let shown: Vec<Step> = Step::ALL
            .into_iter()
            .filter(|step| step.index() >= first.index())
            .collect();
        let current = self.step.index();
        let mut row = frame::context_row(cx);
        for (position, step) in shown.into_iter().enumerate() {
            if position > 0 {
                row = row.child(frame::step_separator(cx));
            }
            let state = match step.index().cmp(&current) {
                std::cmp::Ordering::Less => StepState::Done,
                std::cmp::Ordering::Equal => StepState::Current,
                std::cmp::Ordering::Greater => StepState::Pending,
            };
            let back: OnClick = Box::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.revisit(step, None, window, cx)
            }));
            row = row.child(frame::step_pill(
                format!("ssh-wizard-step-{}", step.index()),
                position + 1,
                step.title(),
                state,
                Some(("Volver a este paso", back)),
                cx,
            ));
        }
        row.into_any_element()
    }

    fn render_origin(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let card = |index: usize, card: Card, cx: &mut Context<'_, Self>| {
            frame::choice_card(
                format!("ssh-origin-{index}"),
                card,
                Box::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.origin_cursor = index;
                    this.advance(window, cx);
                })),
                cx,
            )
        };
        let mut cards = vec![card(
            0,
            Card {
                icon: icons::RENAME,
                title: "Escribir a mano".into(),
                detail: "Host, usuario, puerto y clave".into(),
                mono: false,
                selected: self.origin_cursor == 0,
                dashed: false,
            },
            cx,
        )];
        let note = match &self.hosts {
            ConfigHosts::Loading => Some((icons::LOADER, "Leyendo ~/.ssh/config…")),
            ConfigHosts::Ready(hosts) if hosts.is_empty() => Some((
                icons::INFO_CIRCLE,
                "No hay hosts concretos en ~/.ssh/config; los comodines como «Host *» no \
                 cuentan.",
            )),
            ConfigHosts::Ready(hosts) => {
                for (index, host) in hosts.iter().enumerate() {
                    let row = card(
                        index + 1,
                        Card {
                            icon: icons::SERVER,
                            title: host.clone().into(),
                            detail: "~/.ssh/config".into(),
                            mono: true,
                            selected: self.origin_cursor == index + 1,
                            dashed: false,
                        },
                        cx,
                    );
                    cards.push(row);
                }
                None
            }
        };
        div()
            .flex()
            .flex_col()
            .child(frame::card_list("ssh-origin-list", cards, cx).track_scroll(&self.scroll))
            .when_some(note, |this, (icon, note)| {
                this.child(
                    frame::note(icon, note, cx)
                        .px(metrics.spacing_lg())
                        .pt(metrics.spacing_xs()),
                )
            })
            .into_any_element()
    }

    /// Campo con etiqueta, caja propia (halo de acento al enfocarse, rojo si
    /// no vale) y ayuda debajo; el error sustituye a la ayuda.
    fn render_field(
        &self,
        field: Field,
        trailing: Option<AnyElement>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let info = field.info();
        let input = self.input_of(field).clone();
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        let error = self
            .invalid
            .as_ref()
            .filter(|invalid| invalid.field == field)
            .map(|invalid| invalid.message.clone());
        let invalid = error.is_some();
        let (border, glow) = if invalid {
            (ui.danger.opacity(0.4), Some(ui.danger.opacity(0.2)))
        } else if focused {
            (ui.accent_muted, Some(ui.glow))
        } else {
            (ui.border, None)
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .child(
                div()
                    .flex()
                    .gap(metrics.spacing_xs())
                    .text_size(metrics.palette_detail_size())
                    .child(
                        div()
                            .text_color(ui.muted)
                            .font_weight(FontWeight::MEDIUM)
                            .child(info.label),
                    )
                    .when(info.optional, |this| {
                        this.child(div().text_color(ui.subtle).child("· opcional"))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .pr(metrics.spacing_xs())
                    .rounded(metrics.radius_md())
                    .bg(ui.background.opacity(0.55))
                    .border_1()
                    .border_color(border)
                    .when_some(glow, |this, glow| {
                        this.shadow(vec![metrics.focus_glow(glow)])
                    })
                    .when(field != Field::Name, |this| this.font_family(mono))
                    .child(
                        div().flex_1().min_w_0().child(
                            TextField::new(input)
                                .size(ControlSize::Md)
                                .prefix_icon(if invalid {
                                    icons::ALERT_CIRCLE
                                } else {
                                    field_icon(field)
                                })
                                .borderless()
                                .aria_label(info.label)
                                .full_width(),
                        ),
                    )
                    .when_some(trailing, |this, trailing| this.child(trailing)),
            )
            .child(
                div()
                    .text_size(metrics.palette_meta_size())
                    .text_color(if invalid { ui.danger } else { ui.subtle })
                    .child(SharedString::from(
                        error.unwrap_or_else(|| info.help.to_owned()),
                    )),
            )
            .into_any_element()
    }

    fn render_connection(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let host = self.render_field(Field::Host, None, window, cx);
        let user = self.render_field(Field::User, None, window, cx);
        let port = self.render_field(Field::Port, None, window, cx);
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(host)
            .child(
                div().flex().gap(metrics.spacing_md()).child(user).child(
                    div()
                        .flex_shrink_0()
                        .w(metrics.control_height_sm() * 4.0)
                        .flex()
                        .child(port),
                ),
            )
            .into_any_element()
    }

    fn render_identity(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let pick = Button::new("ssh-identity-pick", "Elegir…")
            .secondary()
            .size(ControlSize::Xs)
            .tooltip("Elegir el archivo de la clave")
            .on_click(cx.listener(|this, _, window, cx| this.pick_identity(window, cx)))
            .into_any_element();
        let identity = self.render_field(Field::Identity, Some(pick), window, cx);
        let name = self.render_field(Field::Name, None, window, cx);
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(identity)
            .child(name)
            .child(frame::note(
                icons::KEY,
                "Contraseñas y passphrases se piden al conectar y nunca se guardan.",
                cx,
            ))
            .into_any_element()
    }

    fn render_summary(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let fields = self.fields(cx);
        let target = steps::target(&fields);
        let rows = [
            (Field::Name, Some(fields.name.trim().to_owned())),
            (Field::Host, Some(target.host.clone())),
            (Field::User, target.user.clone()),
            (Field::Port, target.port.map(|port| port.to_string())),
            (Field::Identity, target.identity.clone()),
        ];
        let label_width = metrics.control_height_sm() * 3.5;
        let lines = rows.into_iter().map(|(field, value)| {
            let empty = match field {
                Field::Port => "22 (o el de ~/.ssh/config)",
                _ => "—",
            };
            let shown = value.filter(|value| !value.is_empty());
            let has_value = shown.is_some();
            let group = SharedString::from(format!("ssh-summary-{field:?}"));
            div()
                .id(group.clone())
                .group(group.clone())
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .h(metrics.control_height_sm())
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_md())
                .cursor_pointer()
                .hover(|this| this.bg(ui.ghost_hover))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.revisit(field.step(), Some(field), window, cx)
                }))
                .child(
                    Icon::new(field_icon(field))
                        .size(IconSize::Sm)
                        .color(ui.subtle),
                )
                .child(
                    div()
                        .w(label_width)
                        .flex_shrink_0()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.muted)
                        .child(field.info().label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.palette_detail_size())
                        .map(|this| match (has_value, field) {
                            (false, _) => this.text_color(ui.subtle),
                            (true, Field::Name) => {
                                this.text_color(ui.text).font_weight(FontWeight::SEMIBOLD)
                            }
                            (true, _) => this.text_color(ui.text).font_family(mono.clone()),
                        })
                        .child(shown.unwrap_or_else(|| empty.to_owned())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .opacity(0.0)
                        .group_hover(group, |this| this.opacity(1.0))
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(Icon::new(icons::RENAME).size(IconSize::Xs).color(ui.subtle))
                        .child("Cambiar"),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p(metrics.spacing_xs())
                    .rounded(metrics.radius_lg())
                    .bg(ui.background.opacity(0.55))
                    .border_1()
                    .border_color(ui.divider)
                    .children(lines),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .child(
                        div()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child("Al abrir una terminal se ejecuta"),
                    )
                    .child(
                        div()
                            .px(metrics.spacing_md())
                            .py(metrics.spacing_sm())
                            .rounded(metrics.radius_md())
                            .bg(ui.ghost_hover)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(mono)
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(target.command(&self.config.ssh.binary)),
                    ),
            )
            .when(self.error.is_none(), |this| {
                this.child(frame::note(
                    icons::KEY,
                    "Contraseñas y passphrases se piden al conectar y nunca se guardan.",
                    cx,
                ))
            })
            .into_any_element()
    }
}

impl Render for SshWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let step = self.step;
        let title = if self.editing.is_some() {
            "Editar perfil SSH"
        } else {
            "Nuevo perfil SSH"
        };
        let header = frame::header(
            icons::SERVER,
            title,
            step.subtitle(),
            None,
            cx.listener(|_, _, _, cx| cx.emit(SshWizardEvent::Cancel)),
            cx,
        );
        let steps = self.render_steps(cx);
        let padded = |content: AnyElement| div().px(metrics.spacing_lg()).child(content);
        let body = match step {
            Step::Origin => self.render_origin(cx),
            Step::Connection => padded(self.render_connection(window, cx)).into_any_element(),
            Step::Identity => padded(self.render_identity(window, cx)).into_any_element(),
            Step::Summary => padded(self.render_summary(cx)).into_any_element(),
        };
        let hints = match step {
            Step::Origin => vec![hint("↑↓", "elegir", cx), hint("enter", "seguir", cx)],
            Step::Summary => vec![hint("ctrl+enter", "guardar", cx), hint("esc", "volver", cx)],
            Step::Connection | Step::Identity => {
                vec![hint("tab", "campo", cx), hint("ctrl+enter", "guardar", cx)]
            }
        };
        let first = step == self.first_step();
        let saving = self.saving;
        let secondary = Button::new("ssh-wizard-back", if first { "Cancelar" } else { "Atrás" })
            .ghost()
            .disabled(saving)
            .on_click(cx.listener(move |this, _, window, cx| {
                if first {
                    cx.emit(SshWizardEvent::Cancel);
                } else {
                    this.back(window, cx);
                }
            }))
            .into_any_element();
        let primary = if step == Step::Summary {
            Button::new(
                "ssh-wizard-save",
                if saving {
                    "Guardando…"
                } else {
                    "Guardar perfil"
                },
            )
            .primary()
            .spinning(saving)
            .when(!saving, |button| button.shortcut("enter"))
            .disabled(saving)
            .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx)))
        } else {
            Button::new("ssh-wizard-next", "Siguiente")
                .primary()
                .shortcut("enter")
                .on_click(cx.listener(|this, _, window, cx| this.advance(window, cx)))
        }
        .into_any_element();
        let footer = frame::footer(hints, vec![secondary, primary], cx);
        div()
            .id("ssh-wizard")
            .key_context(SSH_WIZARD_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_choice(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_choice(-1, cx)))
            .on_action(
                cx.listener(|this, _: &nav::FocusNext, window, cx| this.cycle_field(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::FocusPrevious, window, cx| {
                this.cycle_field(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Advance, window, cx| this.advance(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Confirm, window, cx| this.confirm(window, cx)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(header)
            .child(steps)
            .child(body)
            .when_some(self.error.clone(), |this, error| {
                this.child(frame::alert(icons::ALERT_CIRCLE, ui.danger, error, cx))
            })
            .child(footer)
    }
}
