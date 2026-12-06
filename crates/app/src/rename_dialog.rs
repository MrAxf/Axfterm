//! Diálogo «Renombrar terminal»: un campo con el título actual, ya
//! seleccionado. Enter guarda, Esc cancela y un nombre vacío devuelve la
//! pestaña a su título automático (el nombre del perfil).

use axf_ui::components::{Button, ControlSize, SurfaceExt as _, TextField};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use axf_ui::theme;
use axf_workspace::{Tab, TabId};

use crate::actions::{RENAME_CONTEXT, palette as nav};

/// Resultado del diálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RenameDialogEvent {
    /// Cerrar sin cambios.
    Cancel,
    /// Aplicar el nombre (vacío = volver al automático).
    Submit {
        /// Pestaña a renombrar.
        tab: TabId,
        /// Nombre escrito.
        title: String,
    },
}

/// Vista del diálogo.
pub(crate) struct RenameDialog {
    tab: TabId,
    input: Entity<InputState>,
    /// Título automático, para la pista y «Restaurar».
    auto_title: String,
    /// La pestaña tiene ahora un nombre manual.
    custom: bool,
    focus: FocusHandle,
}

impl std::fmt::Debug for RenameDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenameDialog")
            .field("tab", &self.tab)
            .field("custom", &self.custom)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<RenameDialogEvent> for RenameDialog {}

impl Focusable for RenameDialog {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl RenameDialog {
    pub(crate) fn new(
        tab_id: TabId,
        tab: &Tab,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let auto_title = tab.auto_title.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(auto_title.clone())
                .default_value(tab.title.clone())
        });
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit(cx);
            }
        })
        .detach();
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        Self {
            tab: tab_id,
            input,
            auto_title,
            custom: tab.custom_title,
            focus: cx.focus_handle(),
        }
    }

    fn submit(&mut self, cx: &mut Context<'_, Self>) {
        let title = submitted_title(&self.input.read(cx).value());
        cx.emit(RenameDialogEvent::Submit {
            tab: self.tab,
            title,
        });
    }

    fn reset(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(RenameDialogEvent::Submit {
            tab: self.tab,
            title: String::new(),
        });
    }
}

/// Nombre a aplicar: sin espacios alrededor; vacío vuelve al automático.
fn submitted_title(value: &str) -> String {
    value.trim().to_owned()
}

impl Render for RenameDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let divider = ui.border.opacity(0.6);
        div()
            .key_context(RENAME_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(RenameDialogEvent::Cancel)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width_sm())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_sm())
                    .text_color(ui.text)
                    .text_size(metrics.palette_label_size())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Renombrar terminal"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .px(metrics.spacing_md())
                    .pb(metrics.spacing_md())
                    .child(
                        TextField::new(self.input.clone())
                            .size(ControlSize::Md)
                            .aria_label("Nombre de la terminal")
                            .full_width(),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(format!(
                                "Déjalo vacío para usar el nombre automático: {}",
                                self.auto_title
                            )),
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
                    .when(self.custom, |this| {
                        this.child(
                            Button::new("rename-reset", "Restaurar")
                                .ghost()
                                .tooltip(format!("Volver a «{}»", self.auto_title))
                                .on_click(cx.listener(|this, _, _, cx| this.reset(cx))),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("rename-cancel", "Cancelar").ghost().on_click(
                            cx.listener(|_, _, _, cx| cx.emit(RenameDialogEvent::Cancel)),
                        ),
                    )
                    .child(
                        Button::new("rename-save", "Guardar")
                            .primary()
                            .shortcut("enter")
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::submitted_title;

    #[test]
    fn submitted_title_is_trimmed_and_empty_means_automatic() {
        assert_eq!(submitted_title("  api  "), "api");
        assert_eq!(submitted_title("   "), "");
        assert_eq!(submitted_title(""), "");
    }
}
