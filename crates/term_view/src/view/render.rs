//! Árbol de la vista: marco, grid (`TerminalElement`), ancla IME, avisos,
//! acciones y menú contextual.

use super::TerminalView;
use super::input_handler::ImeAnchor;
use crate::element::{CursorPaint, TerminalElement};
use crate::{CopySelection, FindInTerminal, PasteSelection, TERMINAL_CONTEXT};
use axf_ui::components::{MenuEntry, PopupMenuExt as _};
use axf_ui::gpui::Action;
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::{
    Context, ExternalPaths, InteractiveElement, IntoElement, ModifiersChangedEvent, MouseButton,
    ParentElement, Render, Styled, Window, div,
};
use axf_ui::icons;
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
                .relative()
                .child(TerminalElement {
                    view: view.clone(),
                    state: Rc::clone(&self.state),
                    metrics: self.metrics.clone(),
                    debug: self.debug,
                    preedit,
                    cursor,
                    scrollbar,
                    link_hover: self
                        .hover_link
                        .as_ref()
                        .map(|hover| hover.spans.clone())
                        .unwrap_or_default(),
                })
                .children(self.hint_badges(&palette, background))
                .children(self.link_tooltip(metrics, &palette, background))
                .into_any_element(),
        };

        let border_color = if bell_flash {
            palette.cursor
        } else {
            border.unwrap_or(background)
        };

        let exit_overlay =
            ended.then(|| self.exit_overlay(metrics, &palette, background, exit_info, cx));
        let notice_overlay = self
            .notice
            .clone()
            .map(|notice| self.notice_overlay(metrics, notice, &palette, background, cx));

        // La barra de búsqueda va fuera del árbol de la terminal: su campo no
        // hereda el contexto `Terminal` (Tab, pegar al PTY) ni sus clics.
        let find_bar = self.find.as_ref().map(|find| {
            div()
                .absolute()
                .top(padding + metrics.spacing_xs())
                .right(padding + metrics.spacing_sm())
                .child(find.bar.clone())
        });

        let terminal = div()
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
            .on_action(cx.listener(Self::select_link_action))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                let position = this.last_mouse.0;
                this.update_hover(position, event.modifiers, cx);
            }))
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
            .children(notice_overlay)
            .context_menu(|menu, _, _| {
                let entry = |label: &'static str, icon: &'static str, action: Box<dyn Action>| {
                    MenuEntry::new(label).icon(icon).action(action)
                };
                menu.entry(entry("Copiar", icons::DUPLICATE, Box::new(CopySelection)))
                    .entry(entry("Pegar", icons::FILE_IMPORT, Box::new(PasteSelection)))
                    .separator()
                    .entry(entry("Buscar…", icons::SEARCH, Box::new(FindInTerminal)))
            });

        div()
            .relative()
            .size_full()
            .on_action(cx.listener(Self::find_action))
            .child(terminal)
            .children(find_bar)
    }
}
