//! Avisos sobre el grid: banner de salida del proceso, confirmación para abrir
//! una URL y aviso descartable (pegado rechazado).

use super::TerminalView;
use axf_core::ExitInfo;
use axf_ui::gpui::{
    Context, Div, Hsla, InteractiveElement, MouseButton, MouseUpEvent, ParentElement, Styled,
    Window, div,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::TerminalPalette;

/// Caja flotante común a todos los avisos.
fn banner(
    metrics: UiMetrics,
    palette: &TerminalPalette,
    background: Hsla,
    accent: Hsla,
    opacity: f32,
) -> Div {
    div()
        .absolute()
        .left(metrics.spacing_sm())
        .right(metrics.spacing_sm())
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .px(metrics.spacing_sm())
        .py(metrics.spacing_xs())
        .rounded(metrics.radius_md())
        .border_1()
        .border_color(accent)
        .bg(background.opacity(opacity))
        .text_color(palette.foreground)
}

/// Botón de texto de un aviso.
fn banner_button(
    metrics: UiMetrics,
    label: &'static str,
    background: Hsla,
    foreground: Hsla,
) -> Div {
    div()
        .px(metrics.spacing_sm())
        .py(metrics.spacing_xxs())
        .rounded(metrics.radius_sm())
        .bg(background)
        .text_color(foreground)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label)
}

impl TerminalView {
    /// Banner con el código de salida cuando el proceso terminó.
    pub(super) fn exit_overlay(
        &self,
        metrics: UiMetrics,
        palette: &TerminalPalette,
        background: Hsla,
        exit_info: Option<ExitInfo>,
    ) -> Div {
        let accent = match exit_info {
            Some(info) if info.success => palette.ansi(2),
            Some(_) => palette.ansi(1),
            None => palette.ansi(8),
        };
        let label = exit_info
            .map(ExitInfo::label)
            .unwrap_or_else(|| "proceso terminado".into());
        banner(metrics, palette, background, accent, 0.94)
            .bottom(metrics.spacing_sm())
            .child(label)
    }

    /// Confirmación de Ctrl+clic sobre una URL.
    pub(super) fn url_overlay(
        &self,
        metrics: UiMetrics,
        url: String,
        palette: &TerminalPalette,
        background: Hsla,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        banner(metrics, palette, background, palette.cursor, 0.96)
            .bottom(metrics.spacing_sm())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_1().overflow_hidden().child(url))
            .child(
                banner_button(metrics, "Abrir", palette.ansi(2), background)
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::confirm_url)),
            )
            .child(
                banner_button(metrics, "Cancelar", palette.ansi(8), palette.foreground)
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::cancel_url)),
            )
    }

    /// Aviso descartable en la parte superior.
    pub(super) fn notice_overlay(
        &self,
        metrics: UiMetrics,
        notice: String,
        palette: &TerminalPalette,
        background: Hsla,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        banner(metrics, palette, background, palette.ansi(3), 0.96)
            .top(metrics.spacing_sm())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_1().overflow_hidden().child(notice))
            .child(
                banner_button(metrics, "Cerrar", palette.ansi(8), palette.foreground)
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::dismiss_notice)),
            )
    }

    fn confirm_url(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.stop_propagation();
        if let Some(url) = self.pending_url.take() {
            cx.open_url(&url);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn cancel_url(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.stop_propagation();
        self.pending_url = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn dismiss_notice(
        &mut self,
        _: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        self.notice = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}
