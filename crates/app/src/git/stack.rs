//! Secciones apiladas del panel: cabeceras plegables, divisor arrastrable y
//! reparto del alto (la cuenta es de `sections`).

use axf_ui::components::{Icon, IconSize, text_tooltip};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, DragMoveEvent, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};
use axf_ui::{icons, theme};

use super::sections::{self, Section};
use super::{GitView, parts};
use crate::panes::drag::DragGhost;

/// Divisor entre secciones en arrastre: va encima de la sección abierta
/// `divider + 1`.
#[derive(Clone, Copy, Debug)]
struct SectionDrag {
    divider: usize,
}

impl GitView {
    /// ¿Está plegada la sección?
    fn section_collapsed(&self, section: Section, cx: &App) -> bool {
        self.model
            .read(cx)
            .git_collapsed_sections()
            .contains(section.id())
    }

    /// Pliega o despliega una sección (se guarda en la sesión).
    pub(super) fn set_section_collapsed(
        &mut self,
        section: Section,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.model.update(cx, |model, cx| {
            model.set_git_section_collapsed(section.id(), collapsed, cx)
        });
        cx.notify();
    }

    /// Mueve el divisor `divider` a la altura `y` (coordenadas de ventana).
    fn drag_section(&mut self, divider: usize, y: Pixels, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let open = sections::open_sections(model.git_collapsed_sections());
        let weights = model.git_section_weights().clone();
        let (Some(above), Some(below)) = (open.get(divider), open.get(divider + 1)) else {
            return;
        };
        let bounds = self.section_bounds.borrow();
        let (Some(first), Some(second)) = (bounds.get(above), bounds.get(below)) else {
            return;
        };
        let pair_height = first.size.height + second.size.height;
        if pair_height <= Pixels::ZERO {
            return;
        }
        let fractions = sections::fractions(&weights, &open);
        let start: f32 = fractions[..divider].iter().sum();
        let pair = fractions[divider] + fractions[divider + 1];
        let ratio = (y - first.top()) / pair_height;
        let next = sections::drag(&fractions, divider, start + ratio * pair);
        let weights = sections::to_weights(&weights, &open, &next);
        drop(bounds);
        self.model
            .update(cx, |model, cx| model.set_git_section_weights(weights, cx));
        cx.notify();
    }

    /// Doble clic en un divisor: reparto predeterminado.
    fn reset_sections(&mut self, cx: &mut Context<'_, Self>) {
        let model = self.model.read(cx);
        let open = sections::open_sections(model.git_collapsed_sections());
        let weights = sections::reset_weights(model.git_section_weights(), &open);
        self.model
            .update(cx, |model, cx| model.set_git_section_weights(weights, cx));
        cx.notify();
    }

    /// Secciones apiladas con sus cabeceras y los divisores entre las
    /// abiertas.
    pub(super) fn render_sections(
        &mut self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let (collapsed, weights) = {
            let model = self.model.read(cx);
            (
                model.git_collapsed_sections().clone(),
                model.git_section_weights().clone(),
            )
        };
        let open = sections::open_sections(&collapsed);
        let fractions = sections::fractions(&weights, &open);
        let mut children: Vec<AnyElement> = Vec::new();
        for section in sections::SECTIONS {
            let open_index = open.iter().position(|item| *item == section);
            if let Some(index) = open_index.filter(|index| *index > 0) {
                children.push(self.render_divider(index - 1, cx));
            }
            let header = self.render_section_header(section, open_index.is_some(), cx);
            let Some(index) = open_index else {
                children.push(header);
                continue;
            };
            let body = match section {
                Section::Changes => self.render_changes(window, cx),
                Section::Graph => self.graph.clone().into_any_element(),
            };
            let grow = fractions.get(index).copied().unwrap_or(1.0);
            let bounds = self.section_bounds.clone();
            children.push(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_basis(relative(0.0))
                    .map(|mut this| {
                        this.style().flex_grow = Some(grow);
                        this.style().flex_shrink = Some(1.0);
                        this
                    })
                    .on_prepaint(move |value, _, _| {
                        bounds.borrow_mut().insert(section, value);
                    })
                    .child(header)
                    .child(div().flex().flex_col().flex_1().min_h_0().child(body))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(children)
            .into_any_element()
    }

    /// Cabecera plegable de una sección: chevron y título; a la derecha, el
    /// contador y las líneas o los botones del grafo.
    fn render_section_header(
        &self,
        section: Section,
        open: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let toggle = div()
            .id(SharedString::from(format!("git-section-{}", section.id())))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_sm())
            .px(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .hover(|this| this.bg(ui.ghost_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let collapsed = this.section_collapsed(section, cx);
                this.set_section_collapsed(section, !collapsed, cx);
            }))
            .child(
                Icon::new(if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                })
                .size(IconSize::Xs)
                .color(ui.subtle),
            )
            .child(
                div()
                    .text_size(metrics.text_md())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.text)
                    .child(section.title()),
            )
            .when(section == Section::Changes, |this| {
                this.child(parts::count(self.shown, cx))
                    .child(div().flex_1())
                    .children(parts::line_stat(self.total, cx))
            });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_md())
            .px(metrics.spacing_sm())
            .child(toggle)
            .when(section == Section::Graph, |this| {
                this.children(self.render_graph_tools(cx))
            })
            .into_any_element()
    }

    /// Botones de la cabecera del grafo: alcance y releer.
    fn render_graph_tools(&self, cx: &App) -> [AnyElement; 2] {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let all = self.graph.read(cx).shows_all();
        let scope = self.graph.downgrade();
        let refresh = self.graph.downgrade();
        let pill = div()
            .id("git-graph-scope")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.control_height_xs())
            .px(metrics.spacing_sm())
            .rounded(metrics.radius_full())
            .border_1()
            .border_color(if all { ui.accent_muted } else { ui.divider })
            .when(all, |this| {
                this.bg(ui.accent_soft).font_weight(FontWeight::SEMIBOLD)
            })
            .text_size(metrics.palette_meta_size())
            .text_color(if all { ui.text } else { ui.muted })
            .cursor_pointer()
            .hover(move |this| {
                this.bg(if all { ui.accent_soft } else { ui.ghost_hover })
                    .text_color(ui.text)
            })
            .tooltip(text_tooltip(if all {
                "Todas las ramas; clic para ver solo la actual y su upstream"
            } else {
                "Rama actual y su upstream; clic para ver todas las ramas"
            }))
            .on_click(move |_, _, cx| {
                scope.update(cx, |graph, cx| graph.toggle_scope(cx)).ok();
            })
            .child(
                Icon::new(if all { icons::STACK } else { icons::GIT_BRANCH })
                    .size(IconSize::Xs)
                    .color(if all { ui.accent } else { ui.subtle }),
            )
            .child(if all { "Todas" } else { "Automático" });
        let reload =
            parts::small_button("git-graph-refresh", icons::RESTART, "Releer el historial")
                .on_click(move |_, _, cx| {
                    refresh.update(cx, |graph, cx| graph.refresh(cx)).ok();
                });
        [pill.into_any_element(), reload.into_any_element()]
    }

    /// Divisor arrastrable entre la sección abierta `divider` y la
    /// siguiente; doble clic restablece el reparto.
    fn render_divider(&self, divider: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let group = SharedString::from(format!("git-divider-{divider}"));
        let line = div()
            .h(metrics.splitter())
            .w(relative(0.6))
            .rounded(metrics.radius_full())
            .bg(ui.divider)
            .group_hover(group.clone(), |this| this.bg(ui.accent_muted));
        div()
            .id(("git-divider", divider))
            .group(group)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(metrics.splitter_hit())
            .w_full()
            .cursor_row_resize()
            .child(line)
            .on_drag(SectionDrag { divider }, |_, _, _, cx| {
                cx.new(|_| DragGhost::empty())
            })
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SectionDrag>, _, cx| {
                    let drag = *event.drag(cx);
                    this.drag_section(drag.divider, event.event.position.y, cx);
                }),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.reset_sections(cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element()
    }
}
