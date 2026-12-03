//! Árbol de la vista: marco, grid (`TerminalElement`), ancla IME, avisos,
//! acciones y menú contextual.

use super::TerminalView;
use super::input_handler::ImeAnchor;
use crate::element::{CursorPaint, TerminalElement};
use crate::{CopySelection, PasteSelection, TERMINAL_CONTEXT};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::{
    Context, ExternalPaths, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    Styled, Window, div,
};
use std::rc::Rc;

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let palette = self.metrics.palette;
        let metrics = axf_ui::theme::metrics(cx);
        let background = self.style.background;
        let border = self.style.border;
        let padding = self.style.padding;
        let radius = self.style.radius;
        let has_session = self.session.is_some();
        let view = cx.entity();
        let preedit = self.ime.preedit().to_owned();
        let cursor = CursorPaint {
            focused: self.focus.is_focused(window) && window.is_window_active(),
            visible: self.blink.visible(),
        };
        let scrollbar = self.scrollbar_paint();
        let (ended, exit_info, bell_flash) = {
            let state = self.state.borrow();
            (state.ended, state.exited, state.bell_flash)
        };

        let body = match self.error.clone() {
            Some(error) => div()
                .flex_1()
                .p(metrics.spacing_lg())
                .text_color(palette.foreground)
                .child(error)
                .into_any_element(),
            None => div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(TerminalElement {
                    view: view.clone(),
                    state: Rc::clone(&self.state),
                    metrics: self.metrics.clone(),
                    debug: self.debug,
                    preedit,
                    cursor,
                    scrollbar,
                })
                .into_any_element(),
        };

        let border_color = if bell_flash {
            palette.cursor
        } else {
            border.unwrap_or(background)
        };

        let exit_overlay =
            ended.then(|| self.exit_overlay(metrics, &palette, background, exit_info));
        let url_overlay = self
            .pending_url
            .clone()
            .map(|url| self.url_overlay(metrics, url, &palette, background, cx));
        let notice_overlay = self
            .notice
            .clone()
            .map(|notice| self.notice_overlay(metrics, notice, &palette, background, cx));

        div()
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .bg(background)
            .text_color(palette.foreground)
            .p(padding)
            .rounded_b(radius)
            .border_1()
            .border_color(border_color)
            .key_context(TERMINAL_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop::<ExternalPaths>(cx.listener(Self::on_file_drop))
            .on_action(cx.listener(Self::copy_action))
            .on_action(cx.listener(Self::paste_action))
            .on_action(cx.listener(Self::tab_action))
            .on_action(cx.listener(Self::backtab_action))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .children(has_session.then(|| ImeAnchor {
                focus: self.focus.clone(),
                view,
            }))
            .child(body)
            .children(exit_overlay)
            .children(url_overlay)
            .children(notice_overlay)
            .context_menu(|menu, _, _| {
                menu.menu("Copiar", Box::new(CopySelection))
                    .separator()
                    .menu("Pegar", Box::new(PasteSelection))
            })
    }
}
