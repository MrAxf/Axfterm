//! Cabecera común de las secciones del panel derecho: insignia con el icono
//! de la sección, título, subtítulo con el proyecto (nombre, ubicación y
//! ruta) y acciones fantasma a la derecha. Sin franja ni borde inferior.

use axf_ui::components::{ControlSize, Icon, IconButton, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div,
};
use axf_ui::{icons, theme};
use axf_workspace::{ProjectHost, ProjectId};

use crate::model::AppModel;

/// Proyecto que sigue la sección, tal como lo muestra el subtítulo.
#[derive(Clone, Debug)]
pub(crate) struct HeaderContext {
    pub(crate) name: SharedString,
    pub(crate) host: SharedString,
    pub(crate) host_icon: Option<&'static str>,
    pub(crate) path: SharedString,
}

impl HeaderContext {
    /// Contexto de `project` (`None` si no hay proyecto o ya no existe).
    pub(crate) fn for_project(model: &AppModel, project: Option<ProjectId>) -> Option<Self> {
        let project = model.workspace.project(project?)?;
        let (host, host_icon): (SharedString, _) = match &project.host {
            ProjectHost::Local => ("Local".into(), None),
            ProjectHost::Wsl { distro } => (distro.clone().into(), Some(icons::BRAND_LINUX)),
            ProjectHost::Ssh { .. } => ("SSH".into(), Some(icons::SERVER)),
        };
        Some(Self {
            name: project.name.clone().into(),
            host,
            host_icon,
            path: project.root.display().to_string().into(),
        })
    }
}

/// Acción fantasma de la cabecera.
pub(crate) fn action(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    command: Option<&'static str>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let tooltip = match command {
        Some(command) => crate::titlebar::tooltip(label, command, cx),
        None => label.to_owned(),
    };
    IconButton::new(id, icon)
        .size(ControlSize::Sm)
        .icon_size(IconSize::Md)
        .aria_label(label)
        .tooltip(tooltip)
        .on_click(on_click)
        .into_any_element()
}

/// Pinta la cabecera.
pub(crate) fn render(
    icon: &'static str,
    title: &'static str,
    context: Option<HeaderContext>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    let badge = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(metrics.control_height_md())
        .rounded(metrics.radius_md())
        .bg(ui.accent_soft)
        .border_1()
        .border_color(ui.accent_muted)
        .child(Icon::new(icon).size(IconSize::Md).color(ui.accent));
    let subtitle = match context {
        None => div()
            .text_size(metrics.palette_meta_size())
            .text_color(ui.subtle)
            .child("Sin proyecto")
            .into_any_element(),
        Some(context) => div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(metrics.palette_meta_size())
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.muted)
                    .child(context.name),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .px(metrics.spacing_xs())
                    .rounded(metrics.radius_full())
                    .bg(ui.ghost_hover)
                    .text_color(ui.muted)
                    .when_some(context.host_icon, |this, icon| {
                        this.child(Icon::new(icon).size(IconSize::Xs).color(ui.muted))
                    })
                    .child(context.host),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_family(mono)
                    .text_color(ui.subtle)
                    .child(context.path),
            )
            .into_any_element(),
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(metrics.spacing_md())
        .pl(metrics.spacing_md())
        .pr(metrics.spacing_sm())
        .pt(metrics.spacing_md())
        .pb(metrics.spacing_sm())
        .child(badge)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(metrics.hairline())
                .child(
                    div()
                        .text_size(metrics.palette_label_size())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui.text)
                        .child(title),
                )
                .child(subtitle),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.hairline())
                .children(actions),
        )
        .into_any_element()
}
