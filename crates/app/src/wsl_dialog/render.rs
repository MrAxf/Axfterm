//! Pintado del diálogo WSL: cabecera con la distro, explorador y botonera.

use axf_ui::components::{Button, ControlSize, SegmentedControl, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use axf_ui::theme;

use super::{WslDialog, WslDialogEvent};
use crate::actions::{WSL_CONTEXT, palette as nav};
use crate::folder_browser::key_hint as hint;

impl Render for WslDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        let no_distros = self.distros.is_empty();
        let browser = self.browser.as_ref().map(|(browser, _)| browser.clone());
        let (target, submitting) = browser
            .as_ref()
            .map(|browser| {
                let browser = browser.read(cx);
                (browser.target_display(), browser.is_submitting())
            })
            .unwrap_or_default();
        let add_label = if submitting {
            "Comprobando…"
        } else {
            "Añadir"
        };
        let dialog = cx.entity().downgrade();
        div()
            .key_context(WSL_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(WslDialogEvent::Cancel)))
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
                            .child("Añadir proyecto WSL"),
                    )
                    .when(self.distros.len() > 1, |this| {
                        let distros = self.distros.clone();
                        this.child(
                            SegmentedControl::new("wsl-distro")
                                .options(distros)
                                .selected(self.distro)
                                .size(ControlSize::Xs)
                                .on_select(move |index, window, cx| {
                                    let index = *index;
                                    dialog
                                        .update(cx, |dialog, cx| {
                                            if dialog.distro != index {
                                                dialog.select_distro(index, window, cx);
                                            }
                                        })
                                        .ok();
                                }),
                        )
                    })
                    .when(self.distros.len() == 1, |this| {
                        this.child(
                            div()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.muted)
                                .child(self.distros[0].clone()),
                        )
                    }),
            )
            .when(no_distros, |this| {
                this.child(
                    div()
                        .px(metrics.spacing_md())
                        .pb(metrics.spacing_md())
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.warning)
                        .child("No hay perfiles WSL en config.toml. Añade uno con «wsl.exe -d <distro>» en Ajustes → Perfiles."),
                )
            })
            .when_some(browser, |this, browser| this.child(browser))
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
                    .child(hint("↑↓", "elegir", cx))
                    .child(hint("tab", "entrar", cx))
                    .child(hint("alt+↑", "subir", cx))
                    .child(div().flex_1())
                    .child(
                        Button::new("wsl-cancel", "Cancelar")
                            .ghost()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(WslDialogEvent::Cancel))),
                    )
                    .child(
                        Button::new("wsl-add", SharedString::from(add_label))
                            .primary()
                            .shortcut("ctrl+enter")
                            .tooltip(format!("Añadir {target}"))
                            .disabled(no_distros || submitting)
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            )
    }
}
