//! Pintado del diálogo WSL: cabecera, distros en píldora, explorador y
//! botonera.

use axf_ui::components::{Button, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::{WslDialog, WslDialogEvent, distro_icon};
use crate::actions::{WSL_CONTEXT, palette as nav, wsl as list_nav};
use crate::dialog_frame::{self as frame, key_hint as hint};

impl WslDialog {
    /// Distros en píldora; con una sola, píldora fija.
    fn render_distros(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let several = self.distros.len() > 1;
        let pills = self.distros.iter().enumerate().map(|(index, distro)| {
            let on_click = several.then(|| {
                let dialog = cx.entity().downgrade();
                Box::new(
                    move |_: &_, window: &mut Window, cx: &mut axf_ui::gpui::App| {
                        dialog
                            .update(cx, |dialog, cx| {
                                if dialog.distro != index {
                                    dialog.select_distro(index, window, cx);
                                }
                            })
                            .ok();
                    },
                ) as Box<_>
            });
            frame::choice_pill(
                format!("wsl-distro-{index}"),
                distro_icon(distro),
                distro.clone(),
                several && index == self.distro,
                on_click,
                cx,
            )
        });
        frame::context_row(cx)
            .child(frame::context_label("Distro", cx))
            .children(pills.collect::<Vec<_>>())
            .when(several, |this| {
                this.child(div().flex_1())
                    .child(hint("alt+←→", "cambiar", cx))
            })
            .into_any_element()
    }

    fn render_no_distros(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let code = |text: &'static str| div().font_family(mono.clone()).child(text);
        frame::alert(
            icons::ALERT_TRIANGLE,
            ui.warning,
            div()
                .flex()
                .flex_wrap()
                .gap(metrics.spacing_xs())
                .child("No hay perfiles WSL en")
                .child(code("config.toml."))
                .child("Añade uno con")
                .child(code("wsl.exe -d <distro>"))
                .child("en")
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Ajustes → Perfiles."),
                ),
            cx,
        )
    }
}

impl Render for WslDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let no_distros = self.distros.is_empty();
        let browser = self.browser.as_ref().map(|(browser, _)| browser.clone());
        let (target, submitting, ready) = browser
            .as_ref()
            .map(|browser| {
                let browser = browser.read(cx);
                (
                    browser.target_display(),
                    browser.is_submitting(),
                    browser.is_ready(),
                )
            })
            .unwrap_or_default();
        let add_label = if submitting {
            "Comprobando…"
        } else {
            "Añadir"
        };
        let header = frame::header(
            icons::BRAND_LINUX,
            "Añadir proyecto WSL",
            "Elige la distro y la carpeta raíz del proyecto",
            None,
            cx.listener(|_, _, _, cx| cx.emit(WslDialogEvent::Cancel)),
            cx,
        );
        let footer = frame::footer(
            if no_distros {
                Vec::new()
            } else {
                vec![
                    hint("↑↓", "elegir", cx),
                    hint("tab", "entrar", cx),
                    hint("alt+↑", "subir", cx),
                ]
            },
            vec![
                Button::new("wsl-cancel", "Cancelar")
                    .ghost()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(WslDialogEvent::Cancel)))
                    .into_any_element(),
                Button::new("wsl-add", SharedString::from(add_label))
                    .primary()
                    .spinning(submitting)
                    .when(!submitting, |button| button.shortcut("ctrl+enter"))
                    .tooltip(format!("Añadir {target}"))
                    .disabled(no_distros || submitting || !ready)
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                    .into_any_element(),
            ],
            cx,
        );
        div()
            .key_context(WSL_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(WslDialogEvent::Cancel)))
            .on_action(cx.listener(|this, _: &list_nav::NextDistro, window, cx| {
                this.cycle_distro(1, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &list_nav::PreviousDistro, window, cx| {
                    this.cycle_distro(-1, window, cx);
                }),
            )
            .flex()
            .flex_col()
            .w(metrics.palette_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(header)
            .map(|this| {
                if no_distros {
                    this.child(self.render_no_distros(cx))
                } else {
                    this.child(self.render_distros(cx))
                }
            })
            .when_some(browser, |this, browser| this.child(browser))
            .child(footer)
    }
}
