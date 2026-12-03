//! Panel vacío: pantalla de bienvenida con perfiles, proyectos y atajos.
//!
//! Con el workspace vacío se muestra completa; un panel vacío junto a otros
//! con pestañas usa la versión compacta (solo perfiles y atajos).

use axf_config::ProfileId;
use axf_ui::components::{IconSize, Kbd, ProfileIcon, ProfileIconSource};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, svg,
};
use axf_ui::{brand, icons, theme};
use axf_workspace::{PaneId, ProjectId};

use crate::actions::REGISTRY;
use crate::keymap::ActiveKeymap;
use crate::model::AppModel;

/// Acciones que se enseñan en la bienvenida, en orden.
const WELCOME_ACTIONS: &[&str] = &[
    "palette.open",
    "tab.new",
    "pane.split_right",
    "agents.next_attention",
    "sidebar.toggle",
];
/// Máximo de proyectos listados.
const MAX_PROJECTS: usize = 5;

/// Atajos de la bienvenida: etiqueta del registro y teclas activas.
pub(crate) fn shortcuts(keymap: Option<&ActiveKeymap>) -> Vec<(&'static str, Option<String>)> {
    WELCOME_ACTIONS
        .iter()
        .filter_map(|id| REGISTRY.iter().find(|spec| spec.id == *id))
        .filter(|spec| spec.available())
        .map(|spec| {
            let keys = keymap
                .and_then(|keymap| keymap.0.display_for(spec.id))
                .and_then(|keys| keys.split(" · ").next().map(str::to_owned));
            (spec.label, keys)
        })
        .collect()
}

/// Comando abreviado para la tarjeta: nombre del ejecutable sin ruta ni
/// `.exe`, seguido de sus argumentos.
fn short_command(command: &str) -> String {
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

fn section(title: &'static str, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .text_size(metrics.palette_meta_size())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ui.subtle)
        .child(title.to_uppercase())
        .into_any_element()
}

fn profile_card(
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
    div()
        .id(SharedString::from(format!("welcome-profile-{id}")))
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .w(metrics.font_size * 12.5)
        .p(metrics.spacing_sm())
        .rounded(metrics.radius_lg())
        .bg(ui.text.opacity(0.035))
        .border_1()
        .border_color(ui.text.opacity(0.07))
        .cursor_pointer()
        .hover(move |this| this.bg(ui.accent_soft).border_color(ui.accent_muted))
        .on_click(move |_, window, cx| {
            let profile = id.clone();
            model.update(cx, |model, cx| {
                model.new_tab(None, Some(profile), Some(pane), window, cx);
            });
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(metrics.control_height_md())
                .rounded(metrics.radius_md())
                .bg(ui.text.opacity(0.06))
                .child(
                    ProfileIcon::new(ProfileIconSource::Svg(icon))
                        .size(IconSize::Lg)
                        .color(color),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(metrics.font_size * 0.875)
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

fn project_row(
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
        .hover(move |this| this.bg(ui.text.opacity(0.05)))
        .on_click(move |_, window, cx| {
            model.update(cx, |model, cx| {
                model.new_tab(Some(project), None, Some(pane), window, cx);
            });
        })
        .child(
            svg()
                .path(icons::FOLDER)
                .size(metrics.icon_md())
                .text_color(ui.muted),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(metrics.font_size * 0.875)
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

/// Pinta la bienvenida de un panel vacío.
pub(crate) fn render(model: &Entity<AppModel>, pane: PaneId, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let data = model.read(cx);
    let compact = data.workspace.tab_count() > 0;
    let profiles: Vec<AnyElement> = data
        .config
        .profiles
        .iter()
        .map(|profile| {
            profile_card(
                model,
                pane,
                profile.id.clone(),
                profile.name.clone(),
                short_command(&profile.command),
                crate::icon_ids::profile(profile.icon.as_deref()),
                cx,
            )
        })
        .collect();
    let projects: Vec<AnyElement> = data
        .workspace
        .projects()
        .iter()
        .take(MAX_PROJECTS)
        .map(|project| {
            project_row(
                model,
                pane,
                project.id,
                project.name.clone(),
                crate::statusbar::home_relative(&project.root.to_string_lossy()),
                cx,
            )
        })
        .collect();
    let keys = shortcuts(cx.try_global::<ActiveKeymap>());
    let shortcuts = div()
        .flex()
        .flex_col()
        .gap(metrics.spacing_xs())
        .max_w(metrics.font_size * 25.5)
        .children(keys.into_iter().map(|(label, keys)| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(metrics.spacing_lg())
                .text_size(metrics.font_size * 0.8125)
                .text_color(ui.muted)
                .child(label)
                .when_some(keys, |this, keys| this.child(Kbd::new(keys)))
        }));

    let hero = (!compact).then(|| {
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(metrics.icon_xl() * 2.0)
                    .rounded(metrics.radius_lg())
                    .bg(ui.accent_soft)
                    .border_1()
                    .border_color(ui.accent_muted)
                    .child(
                        svg()
                            .path(icons::AXFTERM)
                            .size(metrics.icon_xl())
                            .text_color(ui.accent),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(metrics.font_size * 1.5)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.text)
                            .child("Axfterm"),
                    )
                    .child(
                        div()
                            .text_size(metrics.font_size * 0.875)
                            .text_color(ui.muted)
                            .child("Tus terminales por proyecto, con tus agentes a la vista."),
                    ),
            )
    });

    div()
        .id(("welcome", pane.get()))
        .size_full()
        .flex()
        .justify_center()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xl())
                .w_full()
                .max_w(metrics.welcome_width())
                .px(metrics.spacing_xl())
                .py(metrics.spacing_xxl() * 2.0)
                .children(hero)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(metrics.spacing_sm())
                        .child(section("Nueva terminal", cx))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(metrics.spacing_sm())
                                .children(profiles),
                        ),
                )
                .when(!compact && !projects.is_empty(), |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(metrics.spacing_xs())
                            .child(section("Proyectos", cx))
                            .children(projects),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(metrics.spacing_sm())
                        .child(section("Atajos", cx))
                        .child(shortcuts),
                ),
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

    #[test]
    fn every_welcome_action_exists_in_the_registry() {
        for id in WELCOME_ACTIONS {
            assert!(
                REGISTRY.iter().any(|spec| spec.id == *id),
                "acción desconocida: {id}"
            );
        }
        assert_eq!(shortcuts(None).len(), WELCOME_ACTIONS.len());
    }
}
