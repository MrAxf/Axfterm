//! Tarjetas de la bienvenida: agentes, perfiles y filas de proyecto.
//!
//! Agentes y perfiles comparten el mismo lenguaje: tarjeta redondeada con el
//! icono en una pastilla y, al pasar el ratón, fondo, borde y halo del color
//! de la marca (o del acento si la marca es monocroma).

use axf_agents::AgentKind;
use axf_config::ProfileId;
use axf_ui::components::{IconSize, ProfileIcon, ProfileIconSource, text_tooltip};
use axf_ui::gpui::{
    AnyElement, App, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, svg,
};
use axf_ui::{brand, icons, theme};
use axf_workspace::{PaneId, ProjectId};

use crate::model::AppModel;

/// Opacidad del fondo de una tarjeta en reposo y con el ratón encima.
const CARD_FILL: f32 = 0.035;
const CARD_FILL_HOVER: f32 = 0.12;
/// Opacidad del borde en reposo y con el ratón encima.
const CARD_EDGE: f32 = 0.07;
const CARD_EDGE_HOVER: f32 = 0.5;
/// Opacidad del halo de la tarjeta con el ratón encima.
const CARD_HALO: f32 = 0.35;

/// Comando abreviado para la tarjeta: nombre del ejecutable sin ruta ni
/// `.exe`, seguido de sus argumentos.
pub(super) fn short_command(command: &str) -> String {
    let command = command.trim();
    let (program, rest) = match command.strip_prefix('"') {
        Some(quoted) => match quoted.split_once('"') {
            Some((program, rest)) => (program, rest),
            None => (quoted, ""),
        },
        None => command
            .split_once(char::is_whitespace)
            .unwrap_or((command, "")),
    };
    let name = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let name = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    let rest = rest.trim();
    if rest.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {rest}")
    }
}

/// Pastilla con el icono de la tarjeta, teñida del color de la marca.
fn icon_badge(icon: &'static str, color: Hsla, cx: &App) -> impl IntoElement {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(metrics.control_height_md())
        .rounded(metrics.radius_md())
        .bg(color.opacity(0.14))
        .border_1()
        .border_color(color.opacity(0.22))
        .child(
            ProfileIcon::new(ProfileIconSource::Svg(icon))
                .size(IconSize::Lg)
                .color(color),
        )
}

/// Tarjeta de un agente: icono y nombre, con el atajo en el tooltip. Lo abre
/// en `pane`.
pub(super) fn agent_card(
    model: &Entity<AppModel>,
    pane: PaneId,
    kind: AgentKind,
    label: String,
    icon: &'static str,
    keys: Option<String>,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let model = model.clone();
    let color = brand::icon_color(icon, ui.accent);
    let tooltip = match keys {
        Some(keys) => format!("Abrir {label} · {keys}"),
        None => format!("Abrir {label}"),
    };
    div()
        .id(SharedString::from(format!("welcome-agent-{kind}")))
        .flex()
        .flex_col()
        .items_center()
        .gap(metrics.spacing_xs())
        .w(metrics.welcome_agent_card_width())
        .px(metrics.spacing_sm())
        .py(metrics.spacing_md())
        .rounded(metrics.radius_lg())
        .bg(ui.text.opacity(CARD_FILL))
        .border_1()
        .border_color(ui.text.opacity(CARD_EDGE))
        .cursor_pointer()
        .hover(move |this| {
            this.bg(color.opacity(CARD_FILL_HOVER))
                .border_color(color.opacity(CARD_EDGE_HOVER))
                .shadow(vec![metrics.focus_glow(color.opacity(CARD_HALO))])
        })
        .on_click(move |_, window, cx| {
            model.update(cx, |model, cx| {
                model.launch_agent(&kind, None, Some(pane), window, cx);
            });
        })
        .child(icon_badge(icon, color, cx))
        .child(
            div()
                .max_w_full()
                .text_size(metrics.text_md())
                .font_weight(FontWeight::MEDIUM)
                .text_color(ui.text)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
        .tooltip(text_tooltip(tooltip))
        .into_any_element()
}

/// Tarjeta de un perfil: abre una terminal nueva en `pane`.
pub(super) fn profile_card(
    model: &Entity<AppModel>,
    pane: PaneId,
    id: ProfileId,
    name: String,
    command: String,
    icon: &'static str,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let model = model.clone();
    let color = brand::icon_color(icon, ui.muted);
    let halo = brand::icon_color(icon, ui.accent);
    div()
        .id(SharedString::from(format!("welcome-profile-{id}")))
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .w(metrics.welcome_card_width())
        .p(metrics.spacing_sm())
        .rounded(metrics.radius_lg())
        .bg(ui.text.opacity(CARD_FILL))
        .border_1()
        .border_color(ui.text.opacity(CARD_EDGE))
        .cursor_pointer()
        .hover(move |this| {
            this.bg(halo.opacity(CARD_FILL_HOVER))
                .border_color(halo.opacity(CARD_EDGE_HOVER))
                .shadow(vec![metrics.focus_glow(halo.opacity(CARD_HALO))])
        })
        .on_click(move |_, window, cx| {
            let profile = id.clone();
            model.update(cx, |model, cx| {
                model.new_tab(None, Some(profile), Some(pane), window, cx);
            });
        })
        .child(icon_badge(icon, color, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(metrics.text_md())
                        .text_color(ui.text)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(name),
                )
                .child(
                    div()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(command),
                ),
        )
        .into_any_element()
}

/// Fila de un proyecto reciente: abre una terminal en su raíz.
pub(super) fn project_row(
    model: &Entity<AppModel>,
    pane: PaneId,
    project: ProjectId,
    name: String,
    root: String,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let model = model.clone();
    div()
        .id(("welcome-project", project.get()))
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .h(metrics.row_height())
        .px(metrics.spacing_sm())
        .rounded(metrics.radius_md())
        .cursor_pointer()
        .hover(move |this| this.bg(ui.ghost_hover))
        .on_click(move |_, window, cx| {
            model.update(cx, |model, cx| {
                model.new_tab(Some(project), None, Some(pane), window, cx);
            });
        })
        .child(
            svg()
                .path(icons::FOLDER)
                .flex_shrink_0()
                .size(metrics.icon_md())
                .text_color(ui.muted),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(metrics.text_md())
                .text_color(ui.text)
                .child(name),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.subtle)
                .child(root),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_command_drops_paths_and_extensions() {
        assert_eq!(
            short_command(r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#),
            "pwsh -NoLogo"
        );
        assert_eq!(
            short_command(r"C:\Windows\System32\wsl.exe -d Ubuntu"),
            "wsl -d Ubuntu"
        );
        assert_eq!(short_command("/usr/bin/bash"), "bash");
        assert_eq!(short_command("cmd"), "cmd");
    }
}
