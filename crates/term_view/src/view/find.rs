//! Búsqueda en el scrollback (M15): abre y cierra la `FindBar`, traduce sus
//! eventos a comandos del motor con *debounce* y le devuelve el recuento.

use super::TerminalView;
use crate::FindInTerminal;
use crate::find::{FindBar, FindBarEvent};
use axf_core::SearchQuery;
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, Subscription, Task, Window,
};
use std::time::Duration;

/// Espera tras teclar antes de buscar.
const QUERY_DEBOUNCE: Duration = Duration::from_millis(120);
/// Espera tras la última salida antes de volver a contar.
const RECOUNT_DEBOUNCE: Duration = Duration::from_millis(250);

/// Barra abierta y sus tareas pendientes.
pub(super) struct FindState {
    pub(super) bar: Entity<FindBar>,
    /// Consulta tecleada que aún no se envió al motor.
    pending: Option<SearchQuery>,
    _debounce: Option<Task<()>>,
    recount: Option<Task<()>>,
    /// El viewport estaba abajo al abrir: al cerrar se vuelve al cursor.
    opened_at_bottom: bool,
    _events: Subscription,
}

impl TerminalView {
    /// `terminal.find`: abre la barra o, si ya está abierta, la reenfoca. La
    /// selección actual, si la hay, pasa a ser el texto buscado.
    pub(super) fn find_action(
        &mut self,
        _: &FindInTerminal,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.find(None, window, cx);
        self.seed_find_from_selection(window, cx);
    }

    /// Abre (o reenfoca) la barra de búsqueda; con `text`, lo busca.
    pub fn find(&mut self, text: Option<&str>, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.parser.is_none() {
            return;
        }
        let bar = match &self.find {
            Some(find) => find.bar.clone(),
            None => self.open_find(window, cx),
        };
        bar.update(cx, |bar, cx| {
            bar.seed(text, window, cx);
            bar.focus(window, cx);
        });
        cx.notify();
    }

    /// `true` con la barra de búsqueda abierta.
    pub fn is_finding(&self) -> bool {
        self.find.is_some()
    }

    /// `true` si el teclado está en la terminal o en su barra de búsqueda.
    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
            || self
                .find
                .as_ref()
                .is_some_and(|find| find.bar.focus_handle(cx).contains_focused(window, cx))
    }

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Entity<FindBar> {
        let bar = cx.new(|cx| FindBar::new(None, window, cx));
        let events = cx.subscribe_in(&bar, window, |view, _, event, window, cx| {
            view.on_find_event(event.clone(), window, cx);
        });
        self.find = Some(FindState {
            bar: bar.clone(),
            pending: None,
            _debounce: None,
            recount: None,
            opened_at_bottom: self.state.borrow().display_offset == 0,
            _events: events,
        });
        self.sync_find(false, cx);
        bar
    }

    /// Pide la selección al motor y la escribe en la barra.
    fn seed_find_from_selection(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.state.borrow().selection.is_none() {
            return;
        }
        let Some(request) = self
            .parser
            .as_ref()
            .and_then(|parser| parser.selection_text())
        else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let Some(text) = request.wait().await else {
                return;
            };
            this.update_in(cx, |view, window, cx| {
                if let Some(find) = &view.find {
                    find.bar
                        .update(cx, |bar, cx| bar.seed(Some(&text), window, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn on_find_event(
        &mut self,
        event: FindBarEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            FindBarEvent::Query(query) => self.queue_query(query, cx),
            FindBarEvent::Step(direction) => {
                // Con una consulta a medio enviar, enviarla ya enfoca la más
                // cercana: no se salta además a la siguiente.
                if self.flush_query() {
                    return;
                }
                if let Some(parser) = &self.parser {
                    parser.search_step(direction);
                }
            }
            FindBarEvent::Close => self.close_find(window, cx),
        }
    }

    fn queue_query(&mut self, query: SearchQuery, cx: &mut Context<'_, Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        // Vaciar el campo quita los resaltados al momento.
        if query.text.is_empty() {
            find.pending = None;
            find._debounce = None;
            if let Some(parser) = &self.parser {
                parser.search(query);
            }
            return;
        }
        find.pending = Some(query);
        find._debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(QUERY_DEBOUNCE).await;
            this.update(cx, |view, _| {
                view.flush_query();
            })
            .ok();
        }));
    }

    /// Envía la consulta pendiente; `true` si había una.
    fn flush_query(&mut self) -> bool {
        let Some(find) = &mut self.find else {
            return false;
        };
        find._debounce = None;
        let Some(query) = find.pending.take() else {
            return false;
        };
        if let Some(parser) = &self.parser {
            parser.search(query);
        }
        true
    }

    /// Cierra la barra, quita los resaltados y devuelve el foco.
    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(find) = self.find.take() else {
            return;
        };
        if let Some(parser) = &self.parser {
            parser.search_clear();
            if find.opened_at_bottom {
                parser.scroll_to_bottom();
            }
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Tras cada frame: pasa el recuento a la barra y, si hubo salida,
    /// programa un recuento.
    pub(super) fn sync_find(&mut self, had_output: bool, cx: &mut Context<'_, Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        {
            let state = self.state.borrow();
            let status = state.search_status.as_ref();
            let alt_screen = state.mode.alt_screen;
            find.bar
                .update(cx, |bar, cx| bar.set_status(status, alt_screen, cx));
        }
        if had_output && find.recount.is_none() {
            find.recount = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RECOUNT_DEBOUNCE).await;
                this.update(cx, |view, _| {
                    if let Some(find) = &mut view.find {
                        find.recount = None;
                    }
                    if let Some(parser) = &view.parser {
                        parser.search_recount();
                    }
                })
                .ok();
            }));
        }
    }
}
