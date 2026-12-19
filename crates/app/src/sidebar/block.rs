//! Bloque de un proyecto: su cabecera y sus terminales colgando de una guía
//! en árbol. Cada tarjeta apunta sus límites y avisa del hover para la ficha
//! lateral ([`super::peek`]).
//!
//! - El proyecto actual se marca en el bloque entero (fondo, borde de acento
//!   y halo), no en su cabecera.
//! - La guía baja desde el chevron de la cabecera y entra en cada tarjeta con
//!   un codo redondeado; acaba en la última tarjeta. El codo de la terminal
//!   activa va en acento y el de una que pide atención, en advertencia.
//! - Cada bloque es un hijo directo de la lista: el desplazamiento por
//!   teclado apunta al bloque ([`super::rows::block_index`]).

use axf_agents::AgentState;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, transparent_black,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};
use axf_workspace::ProjectId;

use super::rows::{SidebarRow, TabEntry};
use super::{SidebarView, peek};

/// Geometría de la guía, derivada de las métricas.
#[derive(Clone, Copy)]
struct Guide {
    /// Centro del chevron de la cabecera, desde el borde del bloque.
    x: Pixels,
    /// Ancho del codo.
    elbow: Pixels,
    /// Aire entre el codo y la tarjeta.
    gap: Pixels,
    /// Separación vertical entre tarjetas.
    spacing: Pixels,
    /// Mitad de la altura de una tarjeta.
    half: Pixels,
}

impl Guide {
    fn new(metrics: UiMetrics) -> Self {
        Self {
            // Mismo cálculo que el carril del chevron de `ListRow`: padding,
            // borde y medio carril.
            x: metrics.spacing_xs() + metrics.hairline() + metrics.icon_lg() / 2.0,
            elbow: metrics.spacing_sm() + metrics.spacing_xxs(),
            gap: metrics.spacing_xs(),
            spacing: metrics.spacing_xxs(),
            half: metrics.sidebar_card_height() / 2.0,
        }
    }

    /// Sangría de las tarjetas: del borde del bloque al de la tarjeta.
    fn indent(self) -> Pixels {
        self.x + self.elbow + self.gap
    }
}

/// Color del codo de una tarjeta.
fn elbow_color(row: &SidebarRow, ui: UiTokens) -> Hsla {
    match row {
        SidebarRow::Tab { active: true, .. } => ui.accent,
        SidebarRow::Tab { entry, .. }
            if entry
                .agent
                .as_ref()
                .is_some_and(|agent| agent.state == AgentState::NeedsAttention) =>
        {
            ui.warning.opacity(0.6)
        }
        _ => ui.border_strong,
    }
}

/// Tarjeta con su tramo de guía: el codo que entra en ella y, si no es la
/// última, la línea que sigue hacia la siguiente.
fn guided(
    card: AnyElement,
    first: bool,
    last: bool,
    color: Hsla,
    guide: Guide,
    ui: UiTokens,
    metrics: UiMetrics,
) -> AnyElement {
    let line = guide.x - metrics.hairline() / 2.0;
    // La primera sube hasta la cabecera.
    let reach = if first {
        guide.spacing + metrics.spacing_xs()
    } else {
        guide.spacing
    };
    let elbow = div()
        .absolute()
        .left(line)
        .top(-reach)
        .w(guide.elbow + guide.gap / 2.0)
        .h(guide.half + reach)
        .border_l_1()
        .border_b_1()
        .border_color(color)
        .rounded_bl(metrics.radius_md());
    let rest = (!last).then(|| {
        div()
            .absolute()
            .left(line)
            .top(guide.half)
            .w(metrics.hairline())
            .h(guide.half + guide.spacing)
            .bg(ui.border_strong)
    });
    div()
        .relative()
        .pl(guide.indent())
        .child(card)
        .child(elbow)
        .children(rest)
        .into_any_element()
}

impl SidebarView {
    /// Tarjeta que apunta sus límites y abre la ficha lateral en hover.
    fn peekable(
        &self,
        project: ProjectId,
        entry: &TabEntry,
        card: AnyElement,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let tab = entry.tab;
        let overlay = self.peek_overlay(project, entry, cx);
        div()
            .id(SharedString::from(format!("peek-{}", tab.get())))
            .relative()
            .child(card)
            .child(peek::track(&self.geometry, peek::Slot::Card(tab)))
            .children(overlay)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover_card(tab, *hovered, cx);
            }))
            .into_any_element()
    }

    /// Agrupa las filas en bloques por proyecto, ya pintadas.
    pub(super) fn render_blocks(
        &self,
        rows: &[SidebarRow],
        list_focused: bool,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let guide = Guide::new(metrics);
        let mut blocks = Vec::new();
        let mut index = 0;
        while index < rows.len() {
            let header = &rows[index];
            let SidebarRow::Project { current, .. } = header else {
                index += 1;
                continue;
            };
            let end = rows[index + 1..]
                .iter()
                .position(|row| matches!(row, SidebarRow::Project { .. }))
                .map_or(rows.len(), |offset| index + 1 + offset);
            let tabs = &rows[index + 1..end];
            let element = self.render_row(header, list_focused, cx);
            let header_element = self.reorderable_row(header, element, cx);
            let cards: Vec<AnyElement> = tabs
                .iter()
                .enumerate()
                .map(|(position, row)| {
                    let element = self.render_row(row, list_focused, cx);
                    let card = self.reorderable_row(row, element, cx);
                    let card = match row {
                        SidebarRow::Tab { project, entry, .. } => {
                            self.peekable(*project, entry, card, cx)
                        }
                        SidebarRow::Project { .. } => card,
                    };
                    guided(
                        card,
                        position == 0,
                        position + 1 == tabs.len(),
                        elbow_color(row, ui),
                        guide,
                        ui,
                        metrics,
                    )
                })
                .collect();
            let has_cards = !cards.is_empty();
            blocks.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .rounded(metrics.item_radius() + metrics.spacing_xxs())
                    .border_1()
                    .border_color(if *current {
                        ui.accent_muted
                    } else {
                        transparent_black()
                    })
                    // Fondo opaco: el halo no debe teñirlo por debajo.
                    .when(*current, |this| {
                        this.bg(ui.sidebar_hover)
                            .shadow(vec![metrics.focus_glow(ui.glow)])
                    })
                    .when(!*current && has_cards, |this| {
                        this.bg(ui.ghost_hover.opacity(0.5))
                    })
                    .child(header_element)
                    .when(has_cards, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(guide.spacing)
                                .pt(guide.spacing)
                                .pr(metrics.spacing_xxs())
                                .pb(metrics.spacing_xs())
                                .children(cards),
                        )
                    })
                    .into_any_element(),
            );
            index = end;
        }
        blocks
    }
}
