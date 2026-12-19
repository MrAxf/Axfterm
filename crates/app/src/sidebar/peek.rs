//! Ficha lateral de una terminal: al pasar el ratón por una tarjeta (o con
//! `I` sobre la del cursor) aparece, siempre a la derecha de la sidebar y con
//! ancho fijo, la ficha de [`crate::tab_sheet`].
//!
//! - [`Geometry`] guarda los límites del último pintado (sidebar, pie y
//!   tarjetas) para colocar la ficha y el lanzador del teclado.
//! - [`PeekState`] lleva el hover con retardo: aparece tras
//!   [`SHOW_DELAY`]; pasar a otra tarjeta con la ficha abierta la cambia al
//!   momento, y al salir se va tras [`HIDE_DELAY`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use axf_ui::gpui::{
    AnchoredPositionMode, AnyElement, Bounds, Context, IntoElement, ParentElement as _, Pixels,
    Styled as _, Task, anchored, canvas, deferred, div, point,
};
use axf_ui::theme;
use axf_workspace::{ProjectId, TabId};

use super::SidebarView;
#[cfg(feature = "studio")]
use super::rows::SidebarRow;
use super::rows::TabEntry;

/// Espera antes de abrir la ficha al pasar el ratón.
pub(crate) const SHOW_DELAY: Duration = Duration::from_millis(350);

/// Espera antes de cerrarla al salir (cruzar el hueco entre tarjetas no la
/// cierra).
pub(crate) const HIDE_DELAY: Duration = Duration::from_millis(150);

/// Qué elemento registra sus límites.
#[derive(Clone, Copy, Debug)]
pub(super) enum Slot {
    Sidebar,
    Dock,
    Card(TabId),
}

/// Límites del último pintado.
#[derive(Debug, Default)]
pub(super) struct Geometry {
    pub(super) sidebar: Option<Bounds<Pixels>>,
    pub(super) dock: Option<Bounds<Pixels>>,
    cards: HashMap<TabId, Bounds<Pixels>>,
}

pub(super) type SharedGeometry = Rc<RefCell<Geometry>>;

/// Capa invisible que apunta los límites de su padre en `geometry`.
pub(super) fn track(geometry: &SharedGeometry, slot: Slot) -> impl IntoElement {
    let geometry = geometry.clone();
    canvas(
        move |bounds, _, _| {
            let mut geometry = geometry.borrow_mut();
            match slot {
                Slot::Sidebar => geometry.sidebar = Some(bounds),
                Slot::Dock => geometry.dock = Some(bounds),
                Slot::Card(tab) => {
                    geometry.cards.insert(tab, bounds);
                }
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Estado de la ficha.
#[derive(Default)]
pub(super) struct PeekState {
    /// Tarjeta cuya ficha se ve.
    shown: Option<TabId>,
    /// Tarjeta bajo el puntero.
    hovered: Option<TabId>,
    /// Abierta con el teclado: sigue al cursor y no la cierra el ratón.
    keyboard: bool,
    task: Option<Task<()>>,
}

impl std::fmt::Debug for PeekState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeekState")
            .field("shown", &self.shown)
            .field("hovered", &self.hovered)
            .finish_non_exhaustive()
    }
}

impl SidebarView {
    /// Entrada o salida del puntero en una tarjeta.
    pub(super) fn hover_card(&mut self, tab: TabId, hovered: bool, cx: &mut Context<'_, Self>) {
        if hovered {
            self.peek.hovered = Some(tab);
            if self.peek.shown.is_some() {
                self.peek.task = None;
                self.peek.keyboard = false;
                self.show_peek(Some(tab), cx);
            } else {
                self.settle_peek(SHOW_DELAY, cx);
            }
        } else if self.peek.hovered == Some(tab) {
            self.peek.hovered = None;
            if !self.peek.keyboard {
                self.settle_peek(HIDE_DELAY, cx);
            }
        }
    }

    /// Tras `delay`, la ficha pasa a la tarjeta bajo el puntero (o se va).
    fn settle_peek(&mut self, delay: Duration, cx: &mut Context<'_, Self>) {
        self.peek.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                let hovered = this.peek.hovered;
                this.show_peek(hovered, cx);
            });
        }));
    }

    fn show_peek(&mut self, tab: Option<TabId>, cx: &mut Context<'_, Self>) {
        if self.peek.shown != tab {
            self.peek.shown = tab;
            cx.notify();
        }
    }

    /// `I`: abre o cierra la ficha de la tarjeta del cursor.
    pub(super) fn toggle_peek_at_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some(super::rows::RowKey::Tab(tab)) = self.cursor else {
            return;
        };
        self.peek.task = None;
        if self.peek.shown == Some(tab) {
            self.peek.keyboard = false;
            self.show_peek(None, cx);
        } else {
            self.peek.keyboard = true;
            self.show_peek(Some(tab), cx);
        }
    }

    /// El cursor se movió: la ficha abierta con el teclado lo sigue.
    pub(super) fn follow_cursor_peek(&mut self, cx: &mut Context<'_, Self>) {
        if !self.peek.keyboard {
            return;
        }
        let tab = match self.cursor {
            Some(super::rows::RowKey::Tab(tab)) => Some(tab),
            _ => None,
        };
        self.peek.keyboard = tab.is_some();
        self.show_peek(tab, cx);
    }

    /// Studio: ficha de la `nth` tarjeta visible.
    #[cfg(feature = "studio")]
    pub(crate) fn studio_peek(&mut self, nth: usize, cx: &mut Context<'_, Self>) {
        let tab = self
            .rows(cx)
            .iter()
            .filter_map(|row| match row {
                SidebarRow::Tab { entry, .. } => Some(entry.tab),
                SidebarRow::Project { .. } => None,
            })
            .nth(nth);
        self.peek.keyboard = true;
        self.show_peek(tab, cx);
    }

    /// Cierra la ficha (Esc, plegar).
    pub(crate) fn hide_peek(&mut self, cx: &mut Context<'_, Self>) {
        self.peek.task = None;
        self.peek.keyboard = false;
        self.peek.hovered = None;
        self.show_peek(None, cx);
    }

    /// La ficha de `entry` si es la que se ve: va dentro del envoltorio de
    /// su tarjeta y se coloca respecto a él en cada pintado, así sigue a la
    /// tarjeta al desplazar la lista. En horizontal, siempre a la derecha de
    /// la sidebar.
    pub(super) fn peek_overlay(
        &self,
        project: ProjectId,
        entry: &TabEntry,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        if self.peek.shown != Some(entry.tab) {
            return None;
        }
        let (sidebar, card) = {
            let geometry = self.geometry.borrow();
            (geometry.sidebar?, *geometry.cards.get(&entry.tab)?)
        };
        let metrics = theme::metrics(cx);
        let sheet = crate::tab_sheet::render(self.model.read(cx), project, entry, cx);
        let offset = point(
            sidebar.right() - card.left() + metrics.spacing_sm(),
            Pixels::ZERO,
        );
        // Caja en la esquina superior izquierda del envoltorio de la tarjeta:
        // el origen local del `anchored` es el de la tarjeta, no el final
        // del flujo.
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(
                    deferred(
                        anchored()
                            .position_mode(AnchoredPositionMode::Local)
                            .position(offset)
                            .snap_to_window_with_margin(metrics.spacing_sm())
                            .child(sheet),
                    )
                    .with_priority(1),
                )
                .into_any_element(),
        )
    }
}
