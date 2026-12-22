//! Barra de estado, alineada con la sidebar y los paneles: los agentes a la
//! izquierda, justo bajo la sidebar ([`agents`]); el contexto de la terminal
//! enfocada donde empiezan los paneles; el aviso de config y la campana a la
//! derecha. Los ajustes viven al pie del raíl derecho y el tema, en la paleta.
//!
//! Solo lee el modelo compartido; cada elemento con acción despacha una acción
//! del registro, así que todo lo que hace también tiene atajo.

mod agents;

use axf_ui::components::text_tooltip;
use axf_ui::components::{IconSize, ProfileIcon, ProfileIconSource};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Action, AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};
use axf_ui::{brand, icons, theme};

use crate::actions::{OpenConfig, ToggleNotifications};
use crate::model::AppModel;
use crate::model::NoticeTone;
use agents::AgentsPeek;
pub(crate) use agents::states_summary;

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
    /// Ancho de la columna de la sidebar (o de su raíl), que la zona de
    /// agentes copia para quedar justo debajo.
    lead: Pixels,
    /// Sidebar plegada: la zona de agentes se reduce al estado más urgente.
    collapsed: bool,
    peek: AgentsPeek,
}

impl std::fmt::Debug for StatusBarView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatusBarView")
            .field("lead", &self.lead)
            .field("collapsed", &self.collapsed)
            .finish_non_exhaustive()
    }
}

impl StatusBarView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            lead: Pixels::ZERO,
            collapsed: false,
            peek: AgentsPeek::default(),
        }
    }

    /// Geometría de la columna de la sidebar; la fija el workspace al pintar.
    pub(crate) fn set_lead(&mut self, lead: Pixels, collapsed: bool, cx: &mut Context<'_, Self>) {
        if self.lead != lead || self.collapsed != collapsed {
            self.lead = lead;
            self.collapsed = collapsed;
            cx.notify();
        }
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

    /// Contexto de la terminal enfocada: perfil, host y directorio.
    fn render_context(&self, cx: &App) -> Vec<AnyElement> {
        let ui = theme::tokens(cx);
        let focused = self.focused(cx);
        let mut items: Vec<AnyElement> = Vec::new();
        if let Some((name, icon)) = focused.profile {
            let color = brand::icon_color(icon, ui.muted);
            // El tamaño de la rejilla solo interesa a ratos: va al tooltip.
            let tooltip = match focused.grid {
                Some((cols, rows)) => format!("Perfil de la terminal · {cols}×{rows} celdas"),
                None => "Perfil de la terminal".to_owned(),
            };
            items.push(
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
            items.push(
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
            items.push(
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
        items
    }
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

/// Un elemento de la barra: píldora fantasma de texto pequeño, como los
/// botones de la sidebar; opcionalmente pulsable.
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
        .h(metrics.statusbar_item_height())
        .px(metrics.spacing_sm())
        .rounded(metrics.radius_md())
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_color(ui.muted)
        .when_some(tooltip, |this, tooltip| this.tooltip(text_tooltip(tooltip)))
        .when(clickable, |this| {
            this.cursor_pointer()
                .hover(move |this| this.bg(ui.ghost_hover).text_color(ui.text))
                .active(move |this| this.bg(ui.ghost_active))
        })
        .when_some(action, |this, action| {
            this.on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        })
}

/// Aviso de `config.toml` con errores: píldora ámbar.
fn config_item(cx: &App) -> AnyElement {
    let ui = theme::tokens(cx);
    item(
        "status-config",
        Some(Box::new(OpenConfig)),
        Some("config.toml tiene errores: se usa la última config válida"),
        cx,
    )
    .bg(ui.warning_soft)
    .text_color(ui.warning)
    .hover(move |this| this.bg(ui.warning_soft.opacity(1.6)).text_color(ui.warning))
    .child(
        ProfileIcon::new(ProfileIconSource::Svg(icons::ALERT_TRIANGLE))
            .size(IconSize::Sm)
            .color(ui.warning),
    )
    .child("config.toml")
    .into_any_element()
}

/// Campana de notificaciones con el número de avisos sin leer.
fn notifications_item(unread: usize, tone: Option<NoticeTone>, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let tooltip = match unread {
        0 => "Notificaciones".to_owned(),
        1 => "Notificaciones · 1 sin leer".to_owned(),
        count => format!("Notificaciones · {count} sin leer"),
    };
    let tooltip = crate::titlebar::tooltip(&tooltip, "notifications.toggle", cx);
    // El tono más grave de lo no leído: error, luego atención.
    let (fill, text) = match tone {
        Some(NoticeTone::Error) => (ui.danger, ui.danger_text),
        Some(NoticeTone::Attention) => (ui.warning, ui.warning_text),
        _ => (ui.accent, ui.accent_text),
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
        let agents = self.render_agents(cx);
        let context = self.render_context(cx);
        let config_error = self.model.read(cx).config_error.is_some();
        let (unread, unread_tone) = {
            let log = &self.model.read(cx).notice_log;
            (log.unread(), log.unread_tone())
        };
        let gap = metrics.canvas_gap();

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .w_full()
            .h(metrics.statusbar_height())
            .bg(ui.chrome)
            .text_size(metrics.palette_meta_size())
            // Columna de la sidebar: mismo ancho y mismo canal a la izquierda.
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .w(self.lead)
                    .h_full()
                    .overflow_hidden()
                    .map(|this| {
                        if self.collapsed {
                            this.justify_center()
                        } else {
                            this.pl(gap)
                        }
                    })
                    .child(agents),
            )
            // Contexto: empieza donde empiezan los paneles.
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(gap)
                    .gap(metrics.spacing_xxs())
                    .overflow_hidden()
                    .children(context),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h_full()
                    .pr(gap)
                    .gap(metrics.spacing_xxs())
                    .when(config_error, |this| this.child(config_item(cx)))
                    .child(notifications_item(unread, unread_tone, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::home_relative;

    #[test]
    fn paths_outside_home_are_kept() {
        assert_eq!(
            home_relative("/definitely/not/home"),
            "/definitely/not/home"
        );
    }
}
