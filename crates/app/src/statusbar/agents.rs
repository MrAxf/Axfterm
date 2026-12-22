//! Zona de agentes de la barra de estado: bajo la sidebar, una píldora por
//! estado con su punto y su número; al pasar el ratón, la ficha con la lista
//! de agentes activos agrupada por estado. El clic en la zona va al siguiente
//! agente que requiere atención.

use std::time::{Duration, SystemTime};

use axf_agents::AgentState;
use axf_ui::brand;
use axf_ui::components::{
    IconSize, ProfileIcon, ProfileIconSource, StatusDot, SurfaceExt as _, text_tooltip,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnchoredPositionMode, AnyElement, Context, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Task, anchored,
    deferred, div, point, px,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::theme::{self, UiTokens};
use axf_workspace::TabId;

use super::StatusBarView;
use crate::actions::NextAttention;
use crate::model::AppModel;
use crate::sidebar::rows::AgentBadge;
use crate::{icon_ids, tab_info};

/// Espera antes de abrir la ficha al pasar el ratón.
const SHOW_DELAY: Duration = Duration::from_millis(300);
/// Espera antes de cerrarla al salir (cruzar a la ficha no la cierra).
const HIDE_DELAY: Duration = Duration::from_millis(180);
/// Con más estados que estos, las píldoras pierden la etiqueta para caber.
const MAX_LABELED_CHIPS: usize = 2;

/// Un agente activo, listo para pintar.
#[derive(Clone, Debug)]
pub(super) struct ActiveAgent {
    tab: TabId,
    title: String,
    project: String,
    badge: AgentBadge,
}

/// Agentes que cuentan en la barra (los inactivos y detenidos no), en orden
/// de sidebar y luego por prioridad de estado.
pub(super) fn active_agents(model: &AppModel) -> Vec<ActiveAgent> {
    let workspace = &model.workspace;
    let mut agents: Vec<ActiveAgent> = workspace
        .projects()
        .iter()
        .flat_map(|project| {
            workspace
                .tabs_of_project(project.id)
                .into_iter()
                .map(move |tab| (project.name.clone(), tab))
        })
        .filter_map(|(project, tab)| {
            let badge = model.agents.badge(tab)?;
            if !counts(badge.state) {
                return None;
            }
            let title = workspace.tab(tab)?.title.clone();
            Some(ActiveAgent {
                tab,
                title,
                project,
                badge,
            })
        })
        .collect();
    // Estable: dentro de un estado se conserva el orden de la sidebar.
    agents.sort_by_key(|agent| std::cmp::Reverse(agent.badge.state.priority()));
    agents
}

/// `true` si el estado cuenta en la barra.
fn counts(state: AgentState) -> bool {
    !matches!(state, AgentState::Idle | AgentState::Stopped)
}

/// Recuento por estado, del más al menos prioritario.
fn tally(agents: &[ActiveAgent]) -> Vec<(AgentState, usize)> {
    AgentState::BY_PRIORITY
        .into_iter()
        .map(|state| {
            let count = agents
                .iter()
                .filter(|agent| agent.badge.state == state)
                .count();
            (state, count)
        })
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// Etiqueta corta de una píldora.
fn chip_label(state: AgentState, count: usize) -> &'static str {
    let plural = count != 1;
    match state {
        AgentState::NeedsAttention => "atención",
        AgentState::Working => "trabajando",
        AgentState::Error if plural => "errores",
        AgentState::Error => "error",
        AgentState::Finished if plural => "terminados",
        AgentState::Finished => "terminado",
        AgentState::Idle if plural => "inactivos",
        AgentState::Idle => "inactivo",
        AgentState::Stopped if plural => "detenidos",
        AgentState::Stopped => "detenido",
    }
}

/// «1 atención, 2 trabajando»: recuento de los estados que cuentan.
pub(crate) fn states_summary(states: &[AgentState]) -> Option<String> {
    let parts: Vec<String> = AgentState::BY_PRIORITY
        .into_iter()
        .filter(|state| counts(*state))
        .filter_map(|state| {
            let count = states.iter().filter(|other| **other == state).count();
            (count > 0).then(|| format!("{count} {}", chip_label(state, count)))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Título de un grupo de la ficha.
fn group_title(state: AgentState) -> &'static str {
    match state {
        AgentState::NeedsAttention => "Necesitan atención",
        AgentState::Working => "Trabajando",
        AgentState::Error => "Con error",
        AgentState::Finished => "Terminados",
        AgentState::Idle => "Inactivos",
        AgentState::Stopped => "Detenidos",
    }
}

/// Resumen legible de los agentes activos para el tooltip de la zona.
pub(super) fn agents_summary(counts: &[(AgentState, usize)]) -> String {
    let parts: Vec<String> = counts
        .iter()
        .map(|(state, count)| {
            let plural = *count != 1;
            let what = match state {
                AgentState::NeedsAttention if plural => "necesitan atención",
                AgentState::NeedsAttention => "necesita atención",
                AgentState::Working => "trabajando",
                AgentState::Error => "con error",
                AgentState::Finished if plural => "terminados",
                AgentState::Finished => "terminado",
                AgentState::Idle if plural => "inactivos",
                AgentState::Idle => "inactivo",
                AgentState::Stopped if plural => "detenidos",
                AgentState::Stopped => "detenido",
            };
            format!("{count} {what}")
        })
        .collect();
    format!("Agentes: {}. Clic para ir al siguiente.", parts.join(", "))
}

/// Fondo y texto de la píldora de un estado: el tinte suave de su color.
fn chip_colors(state: AgentState, ui: UiTokens) -> (Hsla, Hsla) {
    match state {
        AgentState::NeedsAttention => (ui.warning_soft, ui.warning),
        AgentState::Error => (ui.danger_soft, ui.danger),
        AgentState::Working => (ui.accent_soft, ui.text),
        AgentState::Finished => (ui.success.opacity(0.14), ui.text),
        AgentState::Idle | AgentState::Stopped => (ui.ghost_hover, ui.muted),
    }
}

/// Hover de la ficha de agentes.
#[derive(Default)]
pub(super) struct AgentsPeek {
    open: bool,
    over_zone: bool,
    over_sheet: bool,
    task: Option<Task<()>>,
}

impl std::fmt::Debug for AgentsPeek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentsPeek")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl StatusBarView {
    fn hover_zone(&mut self, hovered: bool, cx: &mut Context<'_, Self>) {
        self.peek.over_zone = hovered;
        self.settle_peek(cx);
    }

    fn hover_sheet(&mut self, hovered: bool, cx: &mut Context<'_, Self>) {
        self.peek.over_sheet = hovered;
        self.settle_peek(cx);
    }

    /// Tras el retardo que toque, la ficha se abre o se cierra según dónde
    /// esté el puntero.
    fn settle_peek(&mut self, cx: &mut Context<'_, Self>) {
        let wanted = self.peek.over_zone || self.peek.over_sheet;
        if wanted == self.peek.open {
            self.peek.task = None;
            return;
        }
        let delay = if wanted { SHOW_DELAY } else { HIDE_DELAY };
        self.peek.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                let wanted = this.peek.over_zone || this.peek.over_sheet;
                if this.peek.open != wanted {
                    this.peek.open = wanted;
                    cx.notify();
                }
            });
        }));
    }

    fn close_peek(&mut self, cx: &mut Context<'_, Self>) {
        self.peek = AgentsPeek::default();
        cx.notify();
    }

    /// Zona izquierda: píldoras por estado (o solo la más urgente si la
    /// sidebar está plegada) y, encima, la ficha si está abierta.
    pub(super) fn render_agents(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let agents = active_agents(self.model.read(cx));
        if agents.is_empty() {
            if self.peek.open {
                self.peek = AgentsPeek::default();
            }
            return div()
                .when(!self.collapsed, |this| {
                    this.px(metrics.spacing_sm())
                        .text_color(ui.subtle)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child("Sin agentes activos")
                })
                .into_any_element();
        }
        let tally = tally(&agents);
        let summary = agents_summary(&tally);
        // Plegada: el estado más urgente con el total, para caber en el raíl.
        let chips: Vec<(AgentState, usize)> = if self.collapsed {
            tally
                .first()
                .map(|(state, _)| vec![(*state, agents.len())])
                .unwrap_or_default()
        } else {
            tally
        };
        let labeled = !self.collapsed && chips.len() <= MAX_LABELED_CHIPS;
        let open = self.peek.open;
        let sheet = open.then(|| self.render_sheet(&agents, cx));
        let tooltip = crate::titlebar::tooltip(&summary, "agents.next_attention", cx);

        div()
            .id("status-agents")
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            .h(metrics.statusbar_item_height())
            .px(metrics.spacing_xxs())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .when(open, |this| this.bg(ui.ghost_hover))
            .hover(move |this| this.bg(ui.ghost_hover))
            .active(move |this| this.bg(ui.ghost_active))
            .when(!open, |this| this.tooltip(text_tooltip(tooltip)))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.hover_zone(*hovered, cx)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_peek(cx);
                window.dispatch_action(Box::new(NextAttention), cx);
            }))
            .children(chips.into_iter().map(|(state, count)| {
                let (bg, fg) = chip_colors(state, ui);
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .h(metrics.statusbar_item_height() - metrics.spacing_xs())
                    .pl(metrics.spacing_xxs())
                    .pr(metrics.spacing_xs())
                    .rounded(metrics.radius_full())
                    .bg(bg)
                    .text_color(fg)
                    .child(StatusDot::new(tab_info::agent_status(state)).plain())
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(count.to_string()),
                    )
                    .when(labeled, |this| {
                        this.child(
                            div()
                                .text_color(if state == AgentState::NeedsAttention {
                                    fg
                                } else {
                                    ui.muted
                                })
                                .child(chip_label(state, count)),
                        )
                    })
            }))
            .children(sheet.map(|sheet| {
                // Caja en la esquina superior izquierda de la zona: la ficha
                // crece hacia arriba desde ahí.
                div().absolute().top_0().left_0().child(
                    deferred(
                        anchored()
                            .anchor(Anchor::BottomLeft)
                            .position_mode(AnchoredPositionMode::Local)
                            .position(point(px(0.0), -metrics.spacing_xs()))
                            .snap_to_window_with_margin(metrics.spacing_sm())
                            .child(sheet),
                    )
                    .with_priority(1),
                )
            }))
            .into_any_element()
    }

    /// La ficha: agentes agrupados por estado; clic en uno va a su pestaña.
    fn render_sheet(&self, agents: &[ActiveAgent], cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let now = SystemTime::now();
        let projects = {
            let mut names: Vec<&str> = agents.iter().map(|agent| agent.project.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            names.len()
        };
        let headline = match (agents.len(), projects) {
            (1, _) => "1 activo".to_owned(),
            (count, 1) => format!("{count} activos"),
            (count, projects) => format!("{count} activos en {projects} proyectos"),
        };
        let mut groups: Vec<AnyElement> = Vec::new();
        for state in AgentState::BY_PRIORITY {
            let rows: Vec<AnyElement> = agents
                .iter()
                .filter(|agent| agent.badge.state == state)
                .map(|agent| self.render_row(agent, now, metrics, ui, cx))
                .collect();
            if rows.is_empty() {
                continue;
            }
            groups.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .child(
                        div()
                            .px(metrics.spacing_sm())
                            .pt(metrics.spacing_xs())
                            .text_size(metrics.text_xs())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.subtle)
                            .child(group_title(state)),
                    )
                    .children(rows)
                    .into_any_element(),
            );
        }
        let hint = match crate::titlebar::shortcut("agents.next_attention", cx) {
            Some(keys) => format!("Clic: ir · {keys}: siguiente que requiere atención"),
            None => "Clic: ir a la pestaña".to_owned(),
        };
        div()
            .id("status-agents-sheet")
            .occlude()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.hover_sheet(*hovered, cx)))
            .w(metrics.statusbar_agents_width())
            .flex()
            .flex_col()
            .gap(metrics.spacing_xxs())
            .p(metrics.spacing_xs())
            .overlay_surface(ui, metrics)
            .text_size(metrics.text_md())
            .text_color(ui.text)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_sm())
                    .pt(metrics.spacing_xs())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Agentes"))
                    .child(
                        div()
                            .text_size(metrics.text_sm())
                            .text_color(ui.subtle)
                            .child(headline),
                    ),
            )
            .children(groups)
            .child(
                div()
                    .mt(metrics.spacing_xs())
                    .px(metrics.spacing_sm())
                    .pt(metrics.spacing_xs())
                    .pb(metrics.spacing_xxs())
                    .border_t_1()
                    .border_color(ui.divider)
                    .text_size(metrics.text_xs())
                    .text_color(ui.subtle)
                    .child(hint),
            )
            .into_any_element()
    }

    fn render_row(
        &self,
        agent: &ActiveAgent,
        now: SystemTime,
        metrics: UiMetrics,
        ui: UiTokens,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let badge = &agent.badge;
        let status = tab_info::agent_status(badge.state);
        let icon = icon_ids::agent(&badge.icon);
        let attention = badge.state == AgentState::NeedsAttention;
        let state_color = match badge.state {
            AgentState::Working => ui.accent,
            AgentState::Finished => ui.success,
            _ => status.color(ui),
        };
        let detail = badge
            .message
            .clone()
            .unwrap_or_else(|| badge.state.label().to_owned());
        let time = badge.elapsed(now).or_else(|| badge.ago(now));
        let lane = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .w(metrics.icon_lg())
        };
        let tab = agent.tab;
        div()
            .id(("status-agent", tab.get()))
            .flex()
            .flex_col()
            .gap(metrics.spacing_xxs())
            .px(metrics.spacing_xs())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .when(attention, |this| this.bg(ui.warning_soft))
            .hover(move |this| this.bg(ui.ghost_hover))
            .active(move |this| this.bg(ui.ghost_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_peek(cx);
                this.model
                    .update(cx, |model, cx| model.activate_tab(tab, window, cx));
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .min_w_0()
                    .child(
                        lane().child(
                            ProfileIcon::new(ProfileIconSource::Svg(icon))
                                .size(IconSize::Sm)
                                .color(brand::icon_color(icon, ui.muted)),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(agent.title.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(metrics.text_sm())
                            .text_color(ui.subtle)
                            .child(agent.project.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .min_w_0()
                    .text_size(metrics.text_sm())
                    .child(lane().child(StatusDot::new(status).plain()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(state_color)
                            .child(detail),
                    )
                    .children(
                        time.map(|time| div().flex_shrink_0().text_color(ui.subtle).child(time)),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentState, agents_summary, chip_label, counts, states_summary};

    #[test]
    fn agents_summary_reads_as_a_sentence() {
        assert_eq!(
            agents_summary(&[
                (AgentState::NeedsAttention, 1),
                (AgentState::Working, 2),
                (AgentState::Finished, 3),
            ]),
            "Agentes: 1 necesita atención, 2 trabajando, 3 terminados. Clic para ir al siguiente."
        );
    }

    #[test]
    fn states_are_summarized_by_priority() {
        use AgentState::{Finished, Idle, NeedsAttention, Working};
        assert_eq!(states_summary(&[Idle]), None);
        assert_eq!(
            states_summary(&[Working, Finished, Working, NeedsAttention, Idle]).as_deref(),
            Some("1 atención, 2 trabajando, 1 terminado")
        );
    }

    #[test]
    fn idle_and_stopped_agents_do_not_count() {
        assert!(!counts(AgentState::Idle));
        assert!(!counts(AgentState::Stopped));
        for state in [
            AgentState::NeedsAttention,
            AgentState::Working,
            AgentState::Error,
            AgentState::Finished,
        ] {
            assert!(counts(state), "{state:?}");
        }
    }

    #[test]
    fn chip_labels_agree_in_number() {
        assert_eq!(chip_label(AgentState::Finished, 1), "terminado");
        assert_eq!(chip_label(AgentState::Finished, 2), "terminados");
        assert_eq!(chip_label(AgentState::Error, 3), "errores");
    }
}
