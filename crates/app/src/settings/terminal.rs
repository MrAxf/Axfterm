//! Sección Terminal: muestra viva con la fuente, el interlineado, las
//! ligaduras y el cursor del borrador, y sus grupos de ajustes.

use axf_config::CursorStyle;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Div, Hsla, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};
use axf_ui::theme;

use super::SettingsView;
use super::draft::SettingsSection;
use crate::appearance::terminal_style;

/// Color de un tramo de la muestra: texto normal o índice ANSI.
type Ink = Option<u8>;

/// Líneas de la muestra, por tramos. La última lleva el cursor al final.
const SAMPLE: [&[(Ink, &str)]; 4] = [
    &[
        (Some(4), "~/axfterm "),
        (Some(8), "main "),
        (Some(2), "❯ "),
        (None, "cargo test -p axf_core"),
    ],
    &[(Some(2), "    Finished "), (None, "in 2.31s")],
    &[
        (Some(5), "fn "),
        (Some(4), "area"),
        (None, "(w: "),
        (Some(6), "u32"),
        (None, ") -> "),
        (Some(6), "u32"),
        (None, " { "),
        (Some(5), "if "),
        (None, "w != 0 && w >= 2 { w * w } }"),
    ],
    &[(Some(4), "~/axfterm "), (Some(8), "main "), (Some(2), "❯ ")],
];

impl SettingsView {
    pub(super) fn render_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mut body = vec![self.render_sample(cx)];
        body.extend(self.render_groups(SettingsSection::Terminal, window, cx));
        body
    }

    fn render_sample(&self, cx: &Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let terminal = &self.draft.config().terminal;
        let style = terminal_style(cx, terminal);
        let height = style.line_height.unwrap_or(style.font_size) * 1.2;
        let last = SAMPLE.len() - 1;
        let lines = SAMPLE.iter().enumerate().map(|(index, spans)| {
            div()
                .flex()
                .items_center()
                .h(height)
                .whitespace_nowrap()
                .children(spans.iter().map(|(ink, text)| {
                    let color =
                        ink.map_or(style.palette.foreground, |ansi| style.palette.ansi(ansi));
                    div().flex_shrink_0().text_color(color).child(*text)
                }))
                .when(index == last, |this| {
                    this.child(cursor(
                        terminal.cursor_style,
                        style.palette.cursor,
                        style.font_size * 0.6,
                        height,
                    ))
                })
        });
        div()
            .p(metrics.spacing_md())
            .rounded(metrics.radius_lg())
            .border_1()
            .border_color(ui.divider)
            .bg(style.background)
            .overflow_hidden()
            .font_family(style.font_family.clone())
            .font_features(style.font_features.clone())
            .text_size(style.font_size)
            .children(lines)
            .into_any_element()
    }
}

/// Cursor de la muestra, con la forma elegida.
fn cursor(
    shape: CursorStyle,
    color: Hsla,
    width: axf_ui::gpui::Pixels,
    height: axf_ui::gpui::Pixels,
) -> Div {
    let cell = div().flex().flex_shrink_0().w(width).h(height);
    let line = px(2.0);
    match shape {
        CursorStyle::Block => cell.bg(color),
        CursorStyle::Bar => cell.child(div().w(line).h_full().bg(color)),
        CursorStyle::Underline => cell.items_end().child(div().w_full().h(line).bg(color)),
    }
}
