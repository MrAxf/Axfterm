//! Ficha de una pestaña: al dejar el ratón sobre ella aparece debajo la
//! misma ficha que la sidebar muestra a su derecha ([`crate::tab_sheet`]).
//!
//! Mismos tiempos que la de la sidebar: aparece tras
//! [`SHOW_DELAY`](crate::sidebar::peek::SHOW_DELAY); pasar a otra pestaña con
//! la ficha abierta la cambia al momento y al salir se va tras
//! [`HIDE_DELAY`](crate::sidebar::peek::HIDE_DELAY). Pulsar o arrastrar la
//! pestaña la cierra.

use std::time::Duration;

use axf_ui::gpui::{
    AnchoredPositionMode, AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _,
    Task, anchored, deferred, div, point,
};
use axf_ui::theme;
use axf_workspace::{ProjectId, TabId};

use super::pane::PaneView;
use crate::sidebar::peek::{HIDE_DELAY, SHOW_DELAY};
use crate::sidebar::rows::TabEntry;

/// Estado de la ficha de un panel.
#[derive(Default)]
pub(super) struct TabPeek {
    /// Pestaña cuya ficha se ve.
    shown: Option<TabId>,
    /// Pestaña bajo el puntero.
    hovered: Option<TabId>,
    task: Option<Task<()>>,
}

impl PaneView {
    /// Entrada o salida del puntero en una pestaña.
    pub(super) fn hover_tab(&mut self, tab: TabId, hovered: bool, cx: &mut Context<'_, Self>) {
        if hovered {
            self.peek.hovered = Some(tab);
            if self.peek.shown.is_some() {
                self.peek.task = None;
                self.show_tab_peek(Some(tab), cx);
            } else {
                self.settle_tab_peek(SHOW_DELAY, cx);
            }
        } else if self.peek.hovered == Some(tab) {
            self.peek.hovered = None;
            self.settle_tab_peek(HIDE_DELAY, cx);
        }
    }

    /// Tras `delay`, la ficha pasa a la pestaña bajo el puntero (o se va).
    /// Durante un arrastre no se abre.
    fn settle_tab_peek(&mut self, delay: Duration, cx: &mut Context<'_, Self>) {
        self.peek.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                let hovered = this.peek.hovered.filter(|_| !cx.has_active_drag());
                this.show_tab_peek(hovered, cx);
            });
        }));
    }

    fn show_tab_peek(&mut self, tab: Option<TabId>, cx: &mut Context<'_, Self>) {
        if self.peek.shown != tab {
            self.peek.shown = tab;
            cx.notify();
        }
    }

    /// Cierra la ficha (clic, arrastre) hasta que el puntero vuelva a entrar.
    pub(super) fn hide_tab_peek(&mut self, cx: &mut Context<'_, Self>) {
        self.peek.task = None;
        self.peek.hovered = None;
        self.show_tab_peek(None, cx);
    }

    /// La ficha de `entry` si es la que se ve, colgando bajo su pestaña. Va
    /// dentro del envoltorio de la pestaña y se coloca respecto a él, así
    /// sigue a la pestaña al desplazar la tira.
    pub(super) fn tab_peek_overlay(
        &self,
        project: ProjectId,
        entry: &TabEntry,
        cx: &App,
    ) -> Option<AnyElement> {
        if self.peek.shown != Some(entry.tab) {
            return None;
        }
        let metrics = theme::metrics(cx);
        let sheet = crate::tab_sheet::render(self.model.read(cx), project, entry, cx);
        let offset = point(
            axf_ui::gpui::Pixels::ZERO,
            metrics.control_height_sm() + metrics.spacing_xs(),
        );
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
