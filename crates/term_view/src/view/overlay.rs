//! Avisos sobre el grid: banner de salida del proceso, aviso descartable
//! (pegado rechazado), tooltip del enlace resaltado y etiquetas del modo
//! pistas.

use super::TerminalView;
use super::links::tooltip_text;
use axf_core::ExitInfo;
use axf_ui::gpui::{
    AnyElement, Context, Div, Hsla, InteractiveElement, IntoElement, MouseButton, MouseUpEvent,
    ParentElement, Styled, Window, div, px,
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
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let accent = match exit_info {
            Some(info) if info.success => palette.ansi(2),
            Some(_) => palette.ansi(1),
            None => palette.ansi(8),
        };
        let label = exit_info
            .map(ExitInfo::label)
            .unwrap_or_else(|| "proceso terminado".into());
        let banner = banner(metrics, palette, background, accent, 0.94)
            .bottom(metrics.spacing_sm())
            .child(div().flex_1().overflow_hidden().child(label));
        match self.restart_label {
            Some(restart) => banner
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    banner_button(metrics, restart, accent.opacity(0.35), palette.foreground)
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::request_restart)),
                ),
            None => banner,
        }
    }

    fn request_restart(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        cx.stop_propagation();
        cx.emit(crate::TerminalViewEvent::RestartRequested);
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

    /// Tooltip del enlace resaltado: qué hará el clic. Va pegado bajo el
    /// enlace (o encima, en las últimas filas), relativo al grid.
    pub(super) fn link_tooltip(
        &self,
        metrics: UiMetrics,
        palette: &TerminalPalette,
        background: Hsla,
    ) -> Option<Div> {
        let hover = self.hover_link.as_ref()?;
        let geometry = self.geometry?;
        let bounds = self.grid_bounds?;
        let first = hover.spans.first()?;
        let last = hover.spans.last()?;
        let (cols, rows) = self.grid_size();
        let (text, secondary) = tooltip_text(hover, self.link_settings);

        let mut tooltip = div()
            .absolute()
            .flex()
            .flex_col()
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xxs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(palette.cursor.opacity(0.6))
            .bg(background.opacity(0.97))
            .text_color(palette.foreground)
            .text_size(self.metrics.font_size * 0.85)
            .whitespace_nowrap()
            .child(text)
            .children(secondary.map(|secondary| {
                div()
                    .text_color(palette.ansi(8))
                    .text_size(self.metrics.font_size * 0.75)
                    .child(secondary)
            }));
        // Mitad derecha: se ancla por la derecha para no salirse.
        tooltip = if first.start * 2 > cols {
            let right = geometry.cell_width * cols.saturating_sub(last.end) as f32;
            tooltip.right(right.max(px(0.0)))
        } else {
            tooltip.left(geometry.cell_width * first.start as f32)
        };
        let below = geometry.line_height * (last.row + 1) as f32;
        tooltip = if last.row + 3 < rows {
            tooltip.top(below + metrics.spacing_xxs())
        } else {
            let above = bounds.size.height - geometry.line_height * first.row as f32;
            tooltip.bottom(above + metrics.spacing_xxs())
        };
        Some(tooltip)
    }

    /// Etiquetas del modo pistas sobre el primer carácter de cada enlace.
    pub(super) fn hint_badges(
        &self,
        palette: &TerminalPalette,
        background: Hsla,
    ) -> Vec<AnyElement> {
        let (Some(mode), Some(geometry)) = (&self.hints, self.geometry) else {
            return Vec::new();
        };
        mode.visible()
            .filter_map(|hint| {
                let span = hint.spans.first()?;
                let typed = mode.typed.len().min(hint.label.len());
                let (done, rest) = hint.label.split_at(typed);
                Some(
                    div()
                        .absolute()
                        .left(geometry.cell_width * span.start as f32)
                        .top(geometry.line_height * span.row as f32)
                        .h(geometry.line_height)
                        .flex()
                        .items_center()
                        .px(px(2.0))
                        .rounded(px(3.0))
                        .bg(palette.ansi(3))
                        .text_color(background)
                        .text_size(self.metrics.font_size * 0.9)
                        .font_weight(axf_ui::gpui::FontWeight::BOLD)
                        .child(div().opacity(0.5).child(done.to_owned()))
                        .child(rest.to_owned())
                        .into_any_element(),
                )
            })
            .collect()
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
