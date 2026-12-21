//! Pintado del diálogo SSH: pasos en píldora, perfiles en tarjeta (paso 1) o
//! tarjeta de conexión y explorador remoto (paso 2), con su botonera.

use axf_ui::components::{Button, ControlSize, Icon, IconSize, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::{SshChoice, SshDialog, SshDialogEvent};
use crate::actions::{SSH_CONTEXT, palette as nav, wsl as list_nav};
use crate::dialog_frame::{self as frame, Card, OnClick, StepState, key_hint as hint};
use crate::folder_browser::Connection;

impl SshDialog {
    /// «1 Perfil › 2 Carpeta»; el paso hecho vuelve atrás al pulsarlo.
    fn render_steps(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let (first, second) = if self.browsing.is_some() {
            (StepState::Done, StepState::Current)
        } else {
            (StepState::Current, StepState::Pending)
        };
        let back: OnClick =
            Box::new(cx.listener(|this, _: &ClickEvent, window, cx| this.back(window, cx)));
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .flex_shrink_0()
            .child(frame::step_pill(
                "ssh-step-1",
                1,
                "Perfil",
                first,
                Some(("Volver a los perfiles · Esc", back)),
                cx,
            ))
            .child(frame::step_separator(cx))
            .child(frame::step_pill(
                "ssh-step-2",
                2,
                "Carpeta",
                second,
                None,
                cx,
            ))
            .into_any_element()
    }

    /// Tarjeta de un perfil (o de «Nuevo perfil SSH…» con `host = None`).
    fn render_profile(
        &self,
        index: usize,
        host: Option<&SshChoice>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let card = match host {
            Some(host) => Card {
                icon: icons::SERVER,
                title: host.name.clone().into(),
                detail: host.detail.clone().into(),
                mono: true,
                selected: index == self.selected,
                dashed: false,
            },
            None => Card {
                icon: icons::PLUS,
                title: "Nuevo perfil SSH…".into(),
                detail: "Asistente paso a paso · puede partir de ~/.ssh/config".into(),
                mono: false,
                selected: index == self.selected,
                dashed: true,
            },
        };
        frame::choice_card(
            format!("ssh-host-{index}"),
            card,
            Box::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.selected = index;
                this.accept(window, cx);
            })),
            cx,
        )
    }

    fn render_profiles(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mut cards: Vec<_> = self
            .hosts
            .iter()
            .enumerate()
            .map(|(index, host)| self.render_profile(index, Some(host), cx))
            .collect();
        cards.push(self.render_profile(self.hosts.len(), None, cx));
        let help = if self.hosts.is_empty() {
            "Aún no tienes perfiles SSH: crea uno con el asistente."
        } else {
            "Al seguir se conecta para elegir la carpeta; si hace falta, te pedirá \
             la contraseña o la passphrase. Un mismo perfil sirve para varios \
             proyectos."
        };
        div()
            .flex()
            .flex_col()
            .child(frame::card_list("ssh-hosts", cards, cx))
            .child(
                frame::note(icons::INFO_CIRCLE, help, cx)
                    .px(metrics.spacing_lg())
                    .pt(metrics.spacing_xs()),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(frame::alert(icons::ALERT_CIRCLE, ui.danger, error, cx))
            })
            .into_any_element()
    }

    /// Paso 2: tarjeta del host con el estado de la conexión y «Cambiar».
    fn render_host(
        &self,
        choice: &SshChoice,
        connection: Connection,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let (label, color) = match connection {
            Connection::Starting => ("Conectando…", ui.info),
            Connection::Ready => ("Conectado", ui.success),
            Connection::Unavailable => ("Sin conexión", ui.danger),
        };
        let starting = connection == Connection::Starting;
        frame::context_row(cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(metrics.control_height_md())
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .pl(metrics.spacing_md())
                    .pr(metrics.spacing_xs())
                    .rounded(metrics.radius_md())
                    .bg(ui.background.opacity(0.55))
                    .border_1()
                    .border_color(ui.divider)
                    .child(Icon::new(icons::SERVER).size(IconSize::Sm).color(ui.muted))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(metrics.palette_label_size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(choice.name.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(mono)
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.subtle)
                            .child(choice.detail.clone()),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_shrink_0()
                            .h(metrics.control_height_xs())
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_xs())
                            .px(metrics.spacing_sm())
                            .rounded(metrics.radius_full())
                            .bg(color.opacity(0.14))
                            .text_size(metrics.palette_meta_size())
                            .text_color(color)
                            .map(|this| {
                                if starting {
                                    this.child(
                                        Icon::new(icons::LOADER)
                                            .size(IconSize::Xs)
                                            .color(color)
                                            .spin(true),
                                    )
                                } else {
                                    this.child(
                                        div()
                                            .size(metrics.status_dot())
                                            .rounded(metrics.radius_full())
                                            .bg(color),
                                    )
                                }
                            })
                            .child(label),
                    )
                    .child(
                        Button::new("ssh-change", "Cambiar")
                            .ghost()
                            .size(ControlSize::Xs)
                            .tooltip("Volver a los perfiles · Esc")
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SshDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let browsing = self
            .browsing
            .as_ref()
            .map(|browsing| (browsing.choice.clone(), browsing.browser.clone()));
        let creating = browsing.is_none() && self.selected == self.hosts.len();
        let (primary, tooltip, disabled, submitting) = match &browsing {
            Some((_, browser)) => {
                let browser = browser.read(cx);
                let submitting = browser.is_submitting();
                (
                    if submitting {
                        "Comprobando…"
                    } else {
                        "Añadir"
                    },
                    Some(format!("Añadir {}", browser.target_display())),
                    !browser.is_ready() || submitting,
                    submitting,
                )
            }
            None if creating => ("Crear perfil…", None, false, false),
            None => ("Conectar", None, false, false),
        };
        let subtitle = if browsing.is_some() {
            "Elige la carpeta remota del proyecto"
        } else {
            "Elige con qué perfil conectar"
        };
        let steps = self.render_steps(cx);
        let header = frame::header(
            icons::SERVER,
            "Añadir proyecto SSH",
            subtitle,
            Some(steps),
            cx.listener(|_, _, _, cx| cx.emit(SshDialogEvent::Cancel)),
            cx,
        );
        let body = match &browsing {
            Some((choice, browser)) => {
                let connection = browser.read(cx).connection();
                let host = self.render_host(choice, connection, cx);
                div()
                    .flex()
                    .flex_col()
                    .child(host)
                    .child(browser.clone())
                    .into_any_element()
            }
            None => self.render_profiles(cx),
        };
        let hints = if browsing.is_some() {
            vec![
                hint("↑↓", "elegir", cx),
                hint("tab", "entrar", cx),
                hint("alt+↑", "subir", cx),
            ]
        } else {
            vec![hint("↑↓", "elegir", cx)]
        };
        let footer = frame::footer(
            hints,
            vec![
                Button::new(
                    "ssh-cancel",
                    if browsing.is_some() {
                        "Atrás"
                    } else {
                        "Cancelar"
                    },
                )
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
                .into_any_element(),
                Button::new("ssh-add", SharedString::from(primary))
                    .primary()
                    .spinning(submitting)
                    .when(!submitting, |button| {
                        button.shortcut(if browsing.is_some() {
                            "ctrl+enter"
                        } else {
                            "enter"
                        })
                    })
                    .when_some(tooltip, |button, tooltip| button.tooltip(tooltip))
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                    .into_any_element(),
            ],
            cx,
        );
        div()
            .key_context(SSH_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Cancel, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Accept, window, cx| this.accept(window, cx)))
            .on_action(cx.listener(|this, _: &list_nav::Next, _, cx| this.select(1, cx)))
            .on_action(cx.listener(|this, _: &list_nav::Previous, _, cx| this.select(-1, cx)))
            .flex()
            .flex_col()
            .w(metrics.palette_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(header)
            .child(body)
            .child(footer)
    }
}
