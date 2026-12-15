//! Barra de estado: contexto de la terminal enfocada a la izquierda; estado
//! global (agentes, config, tema) y la campana de notificaciones a la
//! derecha. Los ajustes viven al pie del raíl derecho.
//!
//! Solo lee el modelo compartido; cada elemento con acción despacha una acción
//! del registro, así que todo lo que hace también tiene atajo.

use axf_agents::AgentState;
use axf_ui::components::text_tooltip;
use axf_ui::components::{IconSize, ProfileIcon, ProfileIconSource, StatusDot};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Action, AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};
use axf_ui::{brand, icons, theme};

use crate::actions::{NextAttention, NextTheme, OpenConfig, ToggleNotifications};
use crate::model::AppModel;
use crate::tab_info;

/// Datos de la terminal enfocada.
#[derive(Debug, Default)]
struct Focused {
    profile: Option<(String, &'static str)>,
    host: Option<String>,
    cwd: Option<String>,
    grid: Option<(usize, usize)>,
}

/// Vista de la barra de estado.
pub(crate) struct StatusBarView {
    model: Entity<AppModel>,
}

impl std::fmt::Debug for StatusBarView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatusBarView").finish_non_exhaustive()
    }
}

impl StatusBarView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self { model }
    }

    fn focused(&self, cx: &App) -> Focused {
        let model = self.model.read(cx);
        let Some(tab) = model
            .workspace
            .focused()
            .tab
            .and_then(|tab| model.workspace.tab(tab))
        else {
            return Focused::default();
        };
        let profile = model.profile(&tab.profile_id).map(|profile| {
            (
                profile.name.clone(),
                crate::icon_ids::profile(profile.icon.as_deref()),
            )
        });
        let host = model
            .workspace
            .project(tab.project_id)
            .and_then(|project| {
                project
                    .host
                    .wsl_distro()
                    .map(|distro| format!("WSL · {distro}"))
            })
            .or_else(|| {
                model
                    .profile(&tab.profile_id)
                    .and_then(axf_config::Profile::ssh_host)
                    .map(|host| format!("SSH · {host}"))
            });
        let view = model
            .terminal_view(tab.terminal_id)
            .map(|view| view.read(cx));
        Focused {
            profile,
            host,
            cwd: view
                .and_then(|view| view.cwd())
                .map(|cwd| home_relative(&cwd.to_string_lossy())),
            grid: view
                .filter(|view| view.is_running())
                .map(|view| view.grid_size()),
        }
    }

    /// Recuento de pestañas por estado de agente alertable o en curso.
    fn agents(&self, cx: &App) -> Vec<(AgentState, usize)> {
        let model = self.model.read(cx);
        let mut counts: Vec<(AgentState, usize)> = Vec::new();
        for (tab, _) in model.workspace.tabs() {
            let Some(state) = model.agents.state(tab) else {
                continue;
            };
            if matches!(state, AgentState::Idle | AgentState::Stopped) {
                continue;
            }
            match counts.iter_mut().find(|(known, _)| *known == state) {
                Some((_, count)) => *count += 1,
                None => counts.push((state, 1)),
            }
        }
        counts.sort_by_key(|(state, _)| std::cmp::Reverse(state.priority()));
        counts
    }
}

/// Resumen legible de los agentes activos para el tooltip de la barra.
fn agents_summary(counts: &[(AgentState, usize)]) -> String {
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

/// Sustituye la carpeta personal por `~`.
pub(crate) fn home_relative(path: &str) -> String {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    if !home.is_empty()
        && let Some(rest) = path.strip_prefix(&home)
    {
        return format!("~{rest}");
    }
    path.to_owned()
}

/// Un elemento de la barra: texto pequeño, opcionalmente pulsable.
fn item(
    id: impl Into<SharedString>,
    action: Option<Box<dyn Action>>,
    tooltip: Option<&'static str>,
    cx: &App,
) -> axf_ui::gpui::Stateful<axf_ui::gpui::Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let clickable = action.is_some();
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .h_full()
        .px(metrics.spacing_sm())
        .flex_shrink_0()
        .text_color(ui.muted)
        .when_some(tooltip, |this, tooltip| this.tooltip(text_tooltip(tooltip)))
        .when(clickable, |this| {
            this.cursor_pointer()
                .hover(move |this| this.bg(ui.chrome_hover).text_color(ui.text))
        })
        .when_some(action, |this, action| {
            this.on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        })
}

/// Campana de notificaciones con el número de avisos sin leer.
fn notifications_item(unread: usize, errors: bool, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let tooltip = match unread {
        0 => "Notificaciones".to_owned(),
        1 => "Notificaciones · 1 sin leer".to_owned(),
        count => format!("Notificaciones · {count} sin leer"),
    };
    let tooltip = crate::titlebar::tooltip(&tooltip, "notifications.toggle", cx);
    let (fill, text) = if errors {
        (ui.danger, ui.danger_text)
    } else {
        (ui.accent, ui.accent_text)
    };
    item(
        "status-notifications",
        Some(Box::new(ToggleNotifications)),
        None,
        cx,
    )
    .tooltip(text_tooltip(tooltip))
    .child(
        ProfileIcon::new(ProfileIconSource::Svg(icons::BELL))
            .size(IconSize::Sm)
            .color(if unread > 0 { ui.text } else { ui.subtle }),
    )
    .when(unread > 0, |this| {
        this.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .min_w(metrics.control_height_xs() * 0.8)
                .px(metrics.spacing_xxs())
                .rounded(metrics.radius_full())
                .bg(fill)
                .text_color(text)
                .text_size(metrics.text_xs())
                .child(if unread > 99 {
                    "99+".to_owned()
                } else {
                    unread.to_string()
                }),
        )
    })
    .into_any_element()
}

impl Render for StatusBarView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let focused = self.focused(cx);
        let agents = self.agents(cx);
        let theme_name = theme::state(cx).theme.meta.name.clone();
        let config_error = self.model.read(cx).config_error.clone();
        let (unread, unread_errors) = {
            let log = &self.model.read(cx).notice_log;
            (log.unread(), log.has_unread_errors())
        };
        let separator = || {
            div()
                .w(metrics.hairline())
                .h(metrics.font_size * 0.75)
                .bg(ui.chrome_border)
        };

        let mut left: Vec<AnyElement> = Vec::new();
        if let Some((name, icon)) = focused.profile {
            let color = brand::icon_color(icon, ui.muted);
            // El tamaño de la rejilla solo interesa a ratos: va al tooltip.
            let tooltip = match focused.grid {
                Some((cols, rows)) => format!("Perfil de la terminal · {cols}×{rows} celdas"),
                None => "Perfil de la terminal".to_owned(),
            };
            left.push(
                item("status-profile", None, None, cx)
                    .tooltip(text_tooltip(tooltip))
                    .child(
                        ProfileIcon::new(ProfileIconSource::Svg(icon))
                            .size(IconSize::Sm)
                            .color(color),
                    )
                    .child(name)
                    .into_any_element(),
            );
        }
        if let Some(host) = focused.host {
            left.push(
                item("status-host", None, None, cx)
                    .child(
                        ProfileIcon::new(ProfileIconSource::Svg(icons::BRAND_LINUX))
                            .size(IconSize::Sm),
                    )
                    .child(host)
                    .into_any_element(),
            );
        }
        if let Some(cwd) = focused.cwd {
            left.push(
                item("status-cwd", None, Some("Directorio actual"), cx)
                    .min_w_0()
                    .flex_shrink(1.0)
                    .child(
                        ProfileIcon::new(ProfileIconSource::Svg(icons::FOLDER))
                            .size(IconSize::Sm)
                            .color(ui.subtle),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(cwd),
                    )
                    .into_any_element(),
            );
        }

        let mut right: Vec<AnyElement> = Vec::new();
        if !agents.is_empty() {
            let summary = agents_summary(&agents);
            let chips = agents.into_iter().map(|(state, count)| {
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .child(StatusDot::new(tab_info::agent_status(state)))
                    .child(count.to_string())
            });
            right.push(
                item("status-agents", Some(Box::new(NextAttention)), None, cx)
                    .tooltip(text_tooltip(summary))
                    .gap(metrics.spacing_sm())
                    .child(
                        ProfileIcon::new(ProfileIconSource::Svg(icons::SPARKLES))
                            .size(IconSize::Sm)
                            .color(ui.subtle),
                    )
                    .children(chips)
                    .into_any_element(),
            );
        }
        if config_error.is_some() {
            right.push(
                item(
                    "status-config",
                    Some(Box::new(OpenConfig)),
                    Some("config.toml tiene errores: se usa la última config válida"),
                    cx,
                )
                .text_color(ui.warning)
                .child(
                    ProfileIcon::new(ProfileIconSource::Svg(icons::ALERT_TRIANGLE))
                        .size(IconSize::Sm)
                        .color(ui.warning),
                )
                .child("config.toml")
                .into_any_element(),
            );
        }
        right.push(
            item(
                "status-theme",
                Some(Box::new(NextTheme)),
                Some("Siguiente tema"),
                cx,
            )
            .child(
                ProfileIcon::new(ProfileIconSource::Svg(icons::PALETTE))
                    .size(IconSize::Sm)
                    .color(ui.subtle),
            )
            .child(theme_name)
            .into_any_element(),
        );

        right.push(notifications_item(unread, unread_errors, cx));

        let joined = |items: Vec<AnyElement>| {
            let mut out: Vec<AnyElement> = Vec::with_capacity(items.len() * 2);
            for (index, element) in items.into_iter().enumerate() {
                if index > 0 {
                    out.push(separator().into_any_element());
                }
                out.push(element);
            }
            out
        };

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .w_full()
            .h(metrics.statusbar_height())
            .px(metrics.spacing_xs())
            .bg(ui.chrome)
            .text_size(metrics.palette_meta_size())
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .children(joined(left)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h_full()
                    .children(joined(right)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentState, agents_summary, home_relative};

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
    fn paths_outside_home_are_kept() {
        assert_eq!(
            home_relative("/definitely/not/home"),
            "/definitely/not/home"
        );
    }
}
