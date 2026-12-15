//! Pintado del diálogo SSH: lista de perfiles (paso 1) o explorador remoto
//! (paso 2), con su botonera.

use axf_ui::components::{Button, ListRow, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::SshDialog;
use crate::actions::{SSH_CONTEXT, palette as nav, wsl as list_nav};
use crate::folder_browser::key_hint as hint;

impl SshDialog {
    fn render_profiles(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let new_index = self.hosts.len();
        let mut rows: Vec<_> = self
            .hosts
            .iter()
            .enumerate()
            .map(|(index, host)| {
                ListRow::new(format!("ssh-host-{index}"), host.name.clone())
                    .icon(icons::SERVER)
                    .detail(host.detail.clone())
                    .selected(index == self.selected)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.selected = index;
                        this.accept(window, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        rows.push(
            ListRow::new("ssh-host-new", "Nuevo perfil SSH…")
                .icon(icons::PLUS)
                .detail("Asistente paso a paso")
                .selected(self.selected == new_index)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.selected = this.hosts.len();
                    this.accept(window, cx);
                }))
                .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_md())
            .pb(metrics.spacing_md())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .max_h(metrics.dialog_list_max_height())
                    .overflow_hidden()
                    .children(rows),
            )
            .when(self.hosts.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.muted)
                        .child("Aún no tienes perfiles SSH: crea uno con el asistente."),
                )
            })
            .child(
                div()
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.muted)
                    .child(
                        "Al seguir se conecta para elegir la carpeta; si hace falta, te pedirá \
                         la contraseña o la passphrase. Un mismo perfil sirve para varios \
                         proyectos.",
                    ),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.danger)
                        .child(error),
                )
            })
            .into_any_element()
    }
}

impl Render for SshDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        let browsing = self
            .browsing
            .as_ref()
            .map(|browsing| (browsing.choice.clone(), browsing.browser.clone()));
        let creating = browsing.is_none() && self.selected == self.hosts.len();
        let (primary, tooltip, disabled) = match &browsing {
            Some((_, browser)) => {
                let browser = browser.read(cx);
                let label = if browser.is_submitting() {
                    "Comprobando…"
                } else {
                    "Añadir"
                };
                (
                    label,
                    Some(format!("Añadir {}", browser.target_display())),
                    !browser.is_ready() || browser.is_submitting(),
                )
            }
            None if creating => ("Crear perfil…", None, false),
            None => ("Siguiente", None, false),
        };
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(metrics.spacing_md())
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_sm())
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(ui.text)
                            .text_size(metrics.palette_label_size())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Añadir proyecto SSH"),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(match &browsing {
                                Some((choice, _)) => format!("{} · {}", choice.name, choice.detail),
                                None => "Paso 1/2 · Perfil".to_owned(),
                            }),
                    ),
            )
            .map(|this| match &browsing {
                Some((_, browser)) => this.child(browser.clone()),
                None => this.child(self.render_profiles(cx)),
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_md())
                    .px(metrics.spacing_md())
                    .py(metrics.spacing_sm())
                    .border_t_1()
                    .border_color(divider)
                    .bg(ui.background.opacity(0.35))
                    .map(|this| {
                        if browsing.is_some() {
                            this.child(hint("↑↓", "elegir", cx))
                                .child(hint("tab", "entrar", cx))
                                .child(hint("alt+↑", "subir", cx))
                        } else {
                            this.child(hint("↑↓", "elegir", cx))
                        }
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new(
                            "ssh-cancel",
                            if browsing.is_some() {
                                "Atrás"
                            } else {
                                "Cancelar"
                            },
                        )
                        .ghost()
                        .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    )
                    .child(
                        Button::new("ssh-add", SharedString::from(primary))
                            .primary()
                            .shortcut(if browsing.is_some() {
                                "ctrl+enter"
                            } else {
                                "enter"
                            })
                            .when_some(tooltip, |button, tooltip| button.tooltip(tooltip))
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }
}
