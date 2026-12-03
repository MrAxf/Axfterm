//! Diálogo «Añadir proyecto WSL»: distro (de los perfiles WSL de la config)
//! y ruta POSIX dentro de ella. Solo existe en Windows.

use axf_ui::components::{Button, ControlSize, SegmentedControl, TextField};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use crate::actions::{WSL_CONTEXT, palette as nav};

/// Resultado del diálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WslDialogEvent {
    /// Cerrar sin cambios.
    Cancel,
    /// Añadir el proyecto.
    Submit {
        /// Distro elegida.
        distro: String,
        /// Ruta POSIX.
        root: String,
    },
}

/// Vista del diálogo.
pub(crate) struct WslDialog {
    distros: Vec<String>,
    selected: usize,
    path: Entity<InputState>,
    focus: FocusHandle,
}

impl std::fmt::Debug for WslDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WslDialog")
            .field("distros", &self.distros)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WslDialogEvent> for WslDialog {}

impl Focusable for WslDialog {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WslDialog {
    pub(crate) fn new(
        distros: Vec<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("/home/usuario/proyecto")
                .default_value("/home/")
        });
        cx.subscribe_in(&path, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit(cx);
            }
        })
        .detach();
        path.update(cx, |state, cx| state.focus(window, cx));
        Self {
            distros,
            selected: 0,
            path,
            focus: cx.focus_handle(),
        }
    }

    fn submit(&mut self, cx: &mut Context<'_, Self>) {
        let Some(distro) = self.distros.get(self.selected).cloned() else {
            return;
        };
        let root = self.path.read(cx).value().trim().to_owned();
        if root.is_empty() {
            return;
        }
        cx.emit(WslDialogEvent::Submit { distro, root });
    }
}

impl Render for WslDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let dialog = cx.entity().downgrade();
        let no_distros = self.distros.is_empty();
        let distros = self.distros.clone();
        let selected = self.selected;
        let path = self.path.clone();
        div()
            .key_context(WSL_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(WslDialogEvent::Cancel)))
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .w(metrics.palette_width())
            .p(metrics.spacing_lg())
            .rounded(metrics.radius_lg())
            .bg(ui.surface_raised)
            .border_1()
            .border_color(ui.border_strong)
            .shadow_lg()
            .child(
                div()
                    .text_color(ui.text)
                    .text_size(metrics.palette_label_size())
                    .child("Añadir proyecto WSL"),
            )
            .when(no_distros, |this| {
                this.child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.warning)
                        .child("No hay perfiles WSL en config.toml. Instala una distro y bórrala de [[profiles]] para redescubrir, o añade un perfil «wsl.exe -d <distro>»."),
                )
            })
            .when(!no_distros, move |this| {
                this.child(
                    SegmentedControl::new("wsl-distro")
                        .options(distros)
                        .selected(selected)
                        .full_width()
                        .on_select(move |index, _, cx| {
                            let index = *index;
                            dialog.update(cx, |dialog, cx| {
                                dialog.selected = index;
                                cx.notify();
                            })
                            .ok();
                        }),
                )
            })
            .child(
                TextField::new(path)
                    .size(ControlSize::Md)
                    .prefix_icon(icons::FOLDER)
                    .aria_label("Ruta dentro de la distro")
                    .full_width(),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(metrics.spacing_sm())
                    .child(
                        Button::new("wsl-cancel", "Cancelar")
                            .ghost()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(WslDialogEvent::Cancel))),
                    )
                    .child(
                        Button::new("wsl-add", "Añadir")
                            .primary()
                            .disabled(no_distros)
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            )
    }
}
