//! Modal de login SSH: contraseña, passphrase de la clave o confirmación del
//! host, según lo que pida `ssh`.
//!
//! El campo va enmascarado (con botón para mostrarlo). Enter envía, Esc
//! cancela: `ssh` recibe entonces un fallo y prueba otro método o aborta,
//! como si se hubiera dejado vacío el prompt de la terminal. La respuesta se
//! envía y se suelta; el campo se vacía al cerrar.

use axf_askpass::{AskpassRequest, Zeroizing};
use axf_ui::components::{Button, ControlSize, Icon, IconSize, SurfaceExt as _, TextField};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use crate::actions::{ASKPASS_CONTEXT, palette as nav};
use crate::model::AskpassId;

/// Qué pide `ssh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PromptKind {
    /// `(yes/no/[fingerprint])?` al conectar con un host desconocido.
    HostKey,
    /// Passphrase de una clave privada.
    Passphrase,
    /// Contraseña del usuario remoto.
    Password,
    /// Cualquier otro dato (OTP, PIN…).
    Other,
}

/// Fragmentos del prompt (en minúsculas) que deciden el tipo; gana el primero.
const PROMPT_RULES: &[(&str, PromptKind)] = &[
    ("(yes/no", PromptKind::HostKey),
    ("passphrase", PromptKind::Passphrase),
    ("password", PromptKind::Password),
    ("contraseña", PromptKind::Password),
];

fn classify(prompt: &str) -> PromptKind {
    let lower = prompt.to_lowercase();
    PROMPT_RULES
        .iter()
        .find(|(needle, _)| lower.contains(needle))
        .map_or(PromptKind::Other, |(_, kind)| *kind)
}

impl PromptKind {
    fn title(self, host: Option<&str>) -> String {
        match (self, host) {
            (Self::HostKey, Some(host)) => format!("¿Confiar en {host}?"),
            (Self::HostKey, None) => "¿Confiar en este host?".to_owned(),
            (Self::Passphrase, _) => "Passphrase de la clave SSH".to_owned(),
            (Self::Password, Some(host)) => format!("Contraseña de {host}"),
            (Self::Password, None) => "Contraseña SSH".to_owned(),
            (Self::Other, Some(host)) => format!("{host} pide un dato"),
            (Self::Other, None) => "SSH pide un dato".to_owned(),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::HostKey => icons::SERVER,
            Self::Passphrase | Self::Password | Self::Other => icons::KEY,
        }
    }
}

/// Resultado del modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AskpassDialogEvent {
    /// Respondido o cancelado: el modal se puede cerrar.
    Done,
}

/// Vista del modal.
pub(crate) struct AskpassDialog {
    request: Option<AskpassRequest>,
    id: AskpassId,
    kind: PromptKind,
    title: String,
    prompt: String,
    input: Entity<InputState>,
    focus: FocusHandle,
}

impl std::fmt::Debug for AskpassDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AskpassDialog")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<AskpassDialogEvent> for AskpassDialog {}

impl Focusable for AskpassDialog {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AskpassDialog {
    pub(crate) fn new(
        request: AskpassRequest,
        host: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let kind = classify(&request.prompt);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(kind != PromptKind::Other)
                .placeholder(match kind {
                    PromptKind::Passphrase => "Passphrase",
                    _ => "Contraseña",
                })
        });
        cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit(window, cx);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        if kind == PromptKind::HostKey {
            window.focus(&focus, cx);
        } else {
            input.update(cx, |state, cx| state.focus(window, cx));
        }
        Self {
            id: request.id,
            kind,
            title: kind.title(host.as_deref()),
            prompt: request.prompt.trim().to_owned(),
            request: Some(request),
            input,
            focus,
        }
    }

    /// Petición que muestra.
    pub(crate) fn request_id(&self) -> AskpassId {
        self.id
    }

    fn reply(&mut self, answer: Option<Zeroizing<String>>, cx: &mut Context<'_, Self>) {
        if let Some(request) = self.request.take() {
            match answer {
                Some(answer) => request.answer(answer),
                None => request.cancel(),
            }
        }
        cx.emit(AskpassDialogEvent::Done);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.kind == PromptKind::HostKey {
            return self.reply(Some(Zeroizing::new("yes".to_owned())), cx);
        }
        let answer = Zeroizing::new(self.input.read(cx).value().to_string());
        self.clear_input(window, cx);
        self.reply(Some(answer), cx);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.clear_input(window, cx);
        if self.kind == PromptKind::HostKey {
            return self.reply(Some(Zeroizing::new("no".to_owned())), cx);
        }
        self.reply(None, cx);
    }

    fn clear_input(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input
            .update(cx, |state, cx| state.set_value("", window, cx));
    }
}

impl Drop for AskpassDialog {
    fn drop(&mut self) {
        // Cerrado sin respuesta (pestaña cerrada, ssh muerto): fallo para ssh.
        if let Some(request) = self.request.take() {
            request.cancel();
        }
    }
}

impl Render for AskpassDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        let host_key = self.kind == PromptKind::HostKey;
        div()
            .key_context(ASKPASS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Accept, window, cx| this.submit(window, cx)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width_sm())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_sm())
                    .child(
                        Icon::new(self.kind.icon())
                            .size(IconSize::Md)
                            .color(ui.accent),
                    )
                    .child(
                        div()
                            .text_color(ui.text)
                            .text_size(metrics.palette_label_size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pb(metrics.spacing_md())
                    .child(
                        div()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(self.prompt.clone()),
                    )
                    .when(!host_key, |this| {
                        this.child(
                            TextField::new(self.input.clone())
                                .size(ControlSize::Md)
                                .aria_label("Respuesta para ssh")
                                .mask_toggle()
                                .full_width(),
                        )
                    })
                    .child(
                        div()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.subtle)
                            .child("Axfterm se la pasa a ssh y no la guarda."),
                    ),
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
                    .child(div().flex_1())
                    .child(
                        Button::new("askpass-cancel", if host_key { "No" } else { "Cancelar" })
                            .ghost()
                            .shortcut("escape")
                            .on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))),
                    )
                    .child(
                        Button::new(
                            "askpass-ok",
                            if host_key { "Sí, conectar" } else { "Entrar" },
                        )
                        .primary()
                        .shortcut("enter")
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_classified_by_table() {
        assert_eq!(
            classify("Are you sure you want to continue connecting (yes/no/[fingerprint])? "),
            PromptKind::HostKey
        );
        assert_eq!(
            classify("Enter passphrase for key 'C:\\Users\\me/.ssh/id_ed25519': "),
            PromptKind::Passphrase
        );
        assert_eq!(classify("me@prod's password: "), PromptKind::Password);
        assert_eq!(classify("Verification code: "), PromptKind::Other);
    }
}
