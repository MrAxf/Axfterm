//! Lanzador de la sidebar: abrir una terminal o un agente en un proyecto.
//!
//! - El pie abre en el **proyecto actual**: el icono de terminal (perfil del
//!   proyecto o el global) con su desplegable, el [`LauncherPopover`], y un
//!   botón por agente con el anillo de cuota cuando el CLI la deja en disco.
//! - Con el teclado, `T` abre una terminal en el proyecto de la fila del
//!   cursor y `A` abre el mismo lanzador sobre el pie.

use std::time::{Duration, SystemTime};

use axf_agents::Quota;
use axf_ui::components::{ControlSize, LaunchButton, SplitButton};
use axf_ui::gpui::component::button::Button as KitButton;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels,
    Point, Styled as _, Subscription, Window, div, point,
};
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use super::SidebarView;
use super::rows::RowKey;
use crate::launcher::items::LaunchChoices;
use crate::launcher::{LauncherEvent, LauncherPopover};

/// Lanzador abierto desde el pie o con `A`.
pub(super) struct OpenLauncher {
    pub(super) view: Entity<LauncherPopover>,
    pub(super) position: Point<Pixels>,
    _subscription: Subscription,
}

impl SidebarView {
    /// Pie de la sidebar: terminal y agentes en el proyecto actual.
    pub(super) fn render_dock(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let (project, project_name) = {
            let model = self.model.read(cx);
            let project = model.workspace.current_project()?;
            (project, model.workspace.project(project)?.name.clone())
        };
        let choices = LaunchChoices::of(self.model.read(cx), project, false, cx);
        let now = SystemTime::now();
        let terminal_tip = match &choices.default_profile {
            Some(profile) => format!("Nueva terminal en {project_name} ({profile}) · T"),
            None => format!("Nueva terminal en {project_name} · T"),
        };
        let open = self.model.clone();
        let launcher_open = self.launcher.is_some();
        let toggle = cx.entity().downgrade();
        let terminal = SplitButton::new("sidebar-dock-launch")
            .primary()
            .size(ControlSize::Sm)
            .menu_accessibility_label("Elegir perfil o agente")
            .button(
                KitButton::new("sidebar-dock-terminal")
                    .icon(KitIcon::default().path(icons::TERMINAL))
                    .small()
                    .accessibility_label("Nueva terminal")
                    .tooltip(terminal_tip)
                    .on_click(move |_, window, cx| {
                        open.update(cx, |model, cx| {
                            model.new_tab(Some(project), None, None, window, cx);
                        });
                    }),
            )
            // Sube desde el pie, sobre el botón.
            .on_menu_click(launcher_open, move |_, window, cx| {
                let _ = toggle.update(cx, |this, cx| {
                    if this.launcher.is_some() {
                        this.close_launcher(window, cx);
                    } else if !crate::launcher::just_closed(this.launcher_closed_at) {
                        this.open_launcher(project, window, cx);
                    }
                });
            });
        let agents = choices.agents().map(|(kind, agent)| {
            let launcher = self.model.clone();
            let kind = kind.clone();
            LaunchButton::new(format!("sidebar-dock-agent-{kind}"), agent.icon)
                .size(ControlSize::Sm)
                .diameter(metrics.quick_launch_button())
                .quota(agent.quota.as_ref().map(|quota| quota.used))
                .tooltip(tooltip(
                    &agent.label,
                    &project_name,
                    agent.keys.as_deref(),
                    agent.quota.as_ref(),
                    now,
                ))
                .on_click(move |_, window, cx| {
                    launcher.update(cx, |model, cx| {
                        model.launch_agent(&kind, Some(project), None, window, cx);
                    });
                })
                .into_any_element()
        });
        Some(
            div()
                .relative()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(metrics.spacing_xs())
                .p(metrics.spacing_sm())
                .border_t_1()
                .border_color(ui.divider)
                .child(super::peek::track(&self.geometry, super::peek::Slot::Dock))
                .child(terminal)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .items_center()
                        .children(agents),
                )
                .into_any_element(),
        )
    }

    /// Proyecto de la fila del cursor.
    pub(super) fn cursor_project(&self, cx: &App) -> Option<ProjectId> {
        match self.cursor? {
            RowKey::Project(project) => Some(project),
            RowKey::Tab(tab) => self
                .model
                .read(cx)
                .workspace
                .tab(tab)
                .map(|tab| tab.project_id),
        }
    }

    /// `T`: terminal nueva en el proyecto del cursor.
    pub(super) fn new_terminal_at_cursor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self.cursor_project(cx) else {
            return;
        };
        self.model.update(cx, |model, cx| {
            model.new_tab(Some(project), None, None, window, cx);
        });
    }

    /// `A`: menú del lanzador del proyecto del cursor (o el actual), sobre
    /// el pie.
    pub(super) fn open_launcher_at_cursor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(project) = self
            .cursor_project(cx)
            .or_else(|| self.model.read(cx).workspace.current_project())
        else {
            return;
        };
        self.open_launcher(project, window, cx);
    }

    /// Abre el lanzador de `project` sobre el pie.
    pub(super) fn open_launcher(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let position = self.launcher_position(cx);
        let model = self.model.clone();
        let view = cx.new(|cx| LauncherPopover::new(model, project, None, window, cx));
        let subscription =
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                LauncherEvent::Dismiss => this.close_launcher(window, cx),
                LauncherEvent::Done => {
                    this.launcher = None;
                    cx.notify();
                }
            });
        view.update(cx, |view, cx| view.focus_input(window, cx));
        self.launcher = Some(OpenLauncher {
            view,
            position,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Cierra el lanzador sin abrir nada y devuelve el foco a la lista.
    pub(super) fn close_launcher(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.launcher.take().is_some() {
            self.launcher_closed_at = Some(std::time::Instant::now());
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Esquina superior izquierda del pie, en coordenadas de ventana: el
    /// menú sube desde ahí.
    fn launcher_position(&self, cx: &Context<'_, Self>) -> Point<Pixels> {
        let metrics = theme::metrics(cx);
        let geometry = self.geometry.borrow();
        match (geometry.dock, geometry.sidebar) {
            (Some(dock), _) => point(
                dock.origin.x + metrics.spacing_sm(),
                dock.origin.y - metrics.spacing_xxs(),
            ),
            (None, Some(sidebar)) => point(
                sidebar.origin.x + metrics.spacing_sm(),
                sidebar.bottom() - metrics.spacing_sm(),
            ),
            (None, None) => point(metrics.spacing_sm(), metrics.spacing_sm()),
        }
    }
}

fn percent(used: f32) -> u32 {
    (used * 100.0).round() as u32
}

/// «Abrir Codex en api · Ctrl+Alt+Shift+5» y, si hay cuota, una segunda
/// línea con el consumo y el reinicio.
fn tooltip(
    label: &str,
    project: &str,
    keys: Option<&str>,
    quota: Option<&Quota>,
    now: SystemTime,
) -> String {
    let mut text = format!("Abrir {label} en {project}");
    if let Some(keys) = keys {
        text.push_str(" · ");
        text.push_str(keys);
    }
    if let Some(quota) = quota {
        text.push_str(&format!("\nCuota usada: {} %", percent(quota.used)));
        if let Some(left) = quota.resets_at.and_then(|at| at.duration_since(now).ok()) {
            text.push_str(&format!(" · se reinicia en {}", human(left)));
        }
    }
    text
}

/// Duración corta en español: «45 min», «3 h 20 min», «4 d 2 h».
fn human(duration: Duration) -> String {
    let minutes = duration.as_secs().div_ceil(60);
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) if minutes == 0 => format!("{hours} h"),
        (0, _) => format!("{hours} h {minutes} min"),
        (_, 0) => format!("{days} d"),
        _ => format!("{days} d {hours} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_durations() {
        assert_eq!(human(Duration::from_secs(30)), "1 min");
        assert_eq!(human(Duration::from_secs(45 * 60)), "45 min");
        assert_eq!(human(Duration::from_secs(3 * 3600)), "3 h");
        assert_eq!(human(Duration::from_secs(3 * 3600 + 20 * 60)), "3 h 20 min");
        assert_eq!(human(Duration::from_secs(4 * 86_400 + 2 * 3600)), "4 d 2 h");
    }

    #[test]
    fn tooltip_mentions_project_keys_and_quota() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let quota = Quota {
            used: 0.724,
            window_minutes: Some(300),
            resets_at: Some(now + Duration::from_secs(90 * 60)),
        };
        assert_eq!(
            tooltip("Codex", "api", Some("Ctrl+Alt+Shift+5"), Some(&quota), now),
            "Abrir Codex en api · Ctrl+Alt+Shift+5\nCuota usada: 72 % · se reinicia en 1 h 30 min"
        );
        assert_eq!(
            tooltip("Gemini", "web", None, None, now),
            "Abrir Gemini en web"
        );
    }
}
