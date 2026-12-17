//! Panel vacío: pantalla de bienvenida con agentes, perfiles, proyectos y
//! atajos.
//!
//! Con el proyecto actual sin terminales se muestra completa, con la cabecera
//! del logotipo; un panel vacío junto a otros con pestañas usa la versión
//! compacta (agentes, perfiles y atajos). El contenido se centra si cabe y hace scroll si no.

mod cards;
mod hero;

use axf_ui::components::{Kbd, SectionHeader};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    div, ease_out_quint, relative,
};
use axf_ui::theme;
use axf_workspace::PaneId;

use crate::actions::{self, REGISTRY};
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
/// Retraso relativo entre secciones en la entrada escalonada (fracción de la
/// animación).
const STAGGER: f32 = 0.1;

/// Primera combinación de teclas de una acción.
fn first_keys(keymap: Option<&ActiveKeymap>, action: &str) -> Option<String> {
    keymap
        .and_then(|keymap| keymap.0.display_for(action))
        .and_then(|keys| keys.split(" · ").next().map(str::to_owned))
}

/// Atajos de la bienvenida: etiqueta del registro y teclas activas.
pub(crate) fn shortcuts(keymap: Option<&ActiveKeymap>) -> Vec<(&'static str, Option<String>)> {
    WELCOME_ACTIONS
        .iter()
        .filter_map(|id| REGISTRY.iter().find(|spec| spec.id == *id))
        .filter(|spec| spec.available())
        .map(|spec| (spec.label, first_keys(keymap, spec.id)))
        .collect()
}

/// Sección con cabecera y contenido.
fn section(title: &'static str, body: impl IntoElement, cx: &App) -> Div {
    let metrics = theme::metrics(cx);
    div()
        .flex()
        .flex_col()
        .gap(metrics.spacing_sm())
        .child(SectionHeader::new(title))
        .child(body)
}

/// Rejilla de tarjetas que se reparte en filas en paneles estrechos.
fn grid(cards: Vec<AnyElement>, cx: &App) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(theme::metrics(cx).spacing_sm())
        .children(cards)
}

/// Entrada escalonada: aparece y sube un poco, con un retraso por `index`.
fn entrance(element: Div, pane: PaneId, index: usize, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let rise = metrics.spacing_md();
    let lag = (index as f32 * STAGGER).min(0.6);
    element
        .relative()
        .with_animation(
            SharedString::from(format!("welcome-in-{}-{index}", pane.get())),
            Animation::new(metrics.motion_entrance()).with_easing(ease_out_quint()),
            move |this, delta| {
                let t = ((delta - lag) / (1.0 - lag)).clamp(0.0, 1.0);
                this.opacity(t).top(rise * (1.0 - t))
            },
        )
        .into_any_element()
}

/// Pinta la bienvenida de un panel vacío.
pub(crate) fn render(model: &Entity<AppModel>, pane: PaneId, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let keymap = cx.try_global::<ActiveKeymap>();
    let data = model.read(cx);
    let current = data.workspace.current_project();
    let compact = current.is_some_and(|project| data.workspace.project_has_tabs(project));

    let agents: Vec<AnyElement> = data
        .agents
        .registry()
        .specs()
        .iter()
        .filter(|spec| spec.launchable)
        .map(|spec| {
            let keys = actions::agent_launch_action(spec.id.as_str())
                .and_then(|action| first_keys(keymap, action.id));
            cards::agent_card(
                model,
                pane,
                spec.id.clone(),
                spec.label.clone(),
                crate::icon_ids::agent(&spec.icon),
                keys,
                cx,
            )
        })
        .collect();
    let profile_card = |profile: &axf_config::Profile, cx: &App| {
        cards::profile_card(
            model,
            pane,
            profile.id.clone(),
            profile.name.clone(),
            match &profile.ssh {
                Some(target) => target.label(),
                None => cards::short_command(&profile.command),
            },
            crate::icon_ids::profile(profile.icon.as_deref()),
            cx,
        )
    };
    let profiles: Vec<AnyElement> = data
        .local_profiles()
        .map(|profile| profile_card(profile, cx))
        .collect();
    let ssh_hosts: Vec<AnyElement> = data
        .ssh_profiles()
        .map(|profile| profile_card(profile, cx))
        .collect();
    let projects: Vec<AnyElement> = if compact {
        Vec::new()
    } else {
        data.workspace
            .projects()
            .iter()
            .filter(|project| Some(project.id) != current)
            .take(MAX_PROJECTS)
            .map(|project| {
                cards::project_row(
                    model,
                    project.id,
                    project.name.clone(),
                    crate::statusbar::home_relative(&project.root.to_string_lossy()),
                    cx,
                )
            })
            .collect()
    };
    let shortcuts = div()
        .flex()
        .flex_col()
        .gap(metrics.spacing_xs())
        .max_w(metrics.welcome_shortcuts_width())
        .children(shortcuts(keymap).into_iter().map(|(label, keys)| {
            // La etiqueta cede (con «…») antes que la tecla.
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(metrics.spacing_md())
                .min_w_0()
                .text_size(metrics.text_sm())
                .text_color(ui.muted)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .when_some(keys, |this, keys| {
                    this.child(div().flex_shrink_0().child(Kbd::new(keys)))
                })
        }));

    let mut blocks: Vec<Div> = Vec::new();
    if !compact {
        let project = current
            .and_then(|project| data.workspace.project(project))
            .map(|project| project.name.clone());
        blocks.push(div().child(hero::hero(project, cx)));
    }
    if !agents.is_empty() {
        blocks.push(section("Agentes", grid(agents, cx), cx));
    }
    blocks.push(section("Nueva terminal", grid(profiles, cx), cx));
    if !ssh_hosts.is_empty() {
        blocks.push(section("SSH", grid(ssh_hosts, cx), cx));
    }
    // Proyectos y atajos comparten fila; en paneles estrechos se apilan.
    // Cada columna pide su ancho cómodo como base: si no caben las dos, se
    // apilan en vez de encogerse y desbordar.
    let column = |body: Div, basis| body.flex_grow_1().flex_basis(basis).min_w_0();
    let mut footer = div()
        .flex()
        .flex_wrap()
        .gap_x(metrics.spacing_xxl())
        .gap_y(metrics.spacing_xl());
    if !projects.is_empty() {
        footer = footer.child(column(
            section(
                "Otros proyectos",
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .children(projects),
                cx,
            ),
            metrics.welcome_card_width(),
        ));
    }
    blocks.push(footer.child(column(
        section("Atajos", shortcuts, cx),
        metrics.welcome_shortcuts_basis(),
    )));
    let blocks: Vec<AnyElement> = blocks
        .into_iter()
        .enumerate()
        .map(|(index, block)| entrance(block, pane, index, cx))
        .collect();

    div()
        .relative()
        .size_full()
        .when(!compact, |this| this.child(hero::backdrop(cx)))
        .child(
            div()
                .id(("welcome", pane.get()))
                .size_full()
                .overflow_y_scroll()
                .child(
                    // Columna: el contenido conserva su alto natural, se
                    // centra si cabe y desborda (con scroll) si no.
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .w_full()
                        .min_h(relative(1.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_shrink_0()
                                .gap(metrics.spacing_xl())
                                .w_full()
                                .max_w(metrics.welcome_width())
                                .px(metrics.spacing_xl())
                                .py(metrics.spacing_xxl())
                                .children(blocks),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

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
