//! Fila de un puerto (dos líneas: número, proceso y red; debajo, PID y
//! origen) y cabecera de un grupo de «Todos».

use axf_ui::components::{Icon, IconSize, StatusDot, TabStatus, Tone, text_tooltip};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::{icons, theme};

use super::{Group, Item, PortRow, PortsView, RowAction, menu};
use crate::right_dock::parts::{self, clipped, highlighted};

/// Ancho del panel, en unidades de fuente, por debajo del cual la fila
/// prescinde de lo accesorio.
pub(super) const SLIM_UNITS: f32 = 19.0;

/// Lo que comparten todas las filas de un pintado.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowContext {
    /// La lista tiene el foco.
    pub(super) focused: bool,
    /// Panel estrecho.
    pub(super) slim: bool,
}

/// Direcciones de un puerto, en palabras si son todas.
fn address(row: &PortRow) -> String {
    if row.entry.addresses.iter().any(|ip| ip.is_unspecified()) {
        "todas las interfaces".to_owned()
    } else {
        row.entry.address_label()
    }
}

impl PortsView {
    pub(super) fn render_item(
        &self,
        index: usize,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        match self.items.get(index) {
            Some(Item::Group {
                group,
                count,
                expanded,
            }) => self.render_group(index, *group, *count, *expanded, context, cx),
            Some(Item::Port(row)) => self.render_port(index, row, context, cx),
            None => div().into_any_element(),
        }
    }

    fn is_selected(&self, index: usize) -> bool {
        self.items
            .get(index)
            .is_some_and(|item| self.cursor.as_deref() == Some(item.key().as_str()))
    }

    fn render_group(
        &self,
        index: usize,
        group: Group,
        count: usize,
        expanded: bool,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let label = match group {
            Group::Own => self
                .project
                .and_then(|id| self.model.read(cx).workspace.project(id))
                .map(|project| project.name.clone())
                .unwrap_or_default(),
            Group::Others => "Otros proyectos".to_owned(),
            Group::None => "Sin proyecto".to_owned(),
        };
        parts::row_frame(
            format!("ports-group-{index}"),
            metrics.row_height(),
            self.is_selected(index),
            context.focused,
            cx,
        )
        .flex_shrink_0()
        .gap(metrics.spacing_xs())
        .pr(metrics.spacing_sm())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.select(group.key().to_owned(), cx);
            window.focus(&this.focus, cx);
            this.set_collapsed(group, expanded, cx);
        }))
        .child(parts::chevron(expanded, cx))
        .child(
            clipped()
                .text_size(metrics.palette_detail_size())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.muted)
                .child(label),
        )
        .child(parts::count(count, cx))
        .into_any_element()
    }

    fn render_port(
        &self,
        index: usize,
        row: &PortRow,
        context: RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let query = self.filter.query();
        let key = row.key();
        let busy = self.busy.contains(&key);
        let hovered = self.hovered == Some(index) && !busy;
        let ours = row
            .owner
            .is_some_and(|owner| Some(owner.project) == self.project);
        let dimmed = row.relay.is_some();
        let chip = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(metrics.port_chip_width())
            .h(metrics.dock_row_icon())
            .rounded(metrics.radius_md())
            .border_1()
            .map(|this| {
                if ours {
                    this.bg(ui.accent_soft)
                        .border_color(ui.accent_muted)
                        .text_color(ui.accent)
                } else {
                    this.bg(ui.background.opacity(0.55))
                        .border_color(ui.divider)
                        .text_color(ui.muted)
                }
            })
            .when(dimmed, |this| this.opacity(0.6))
            .font_family(mono)
            .font_weight(FontWeight::SEMIBOLD)
            // «:3000» también encuentra el puerto.
            .child(highlighted(
                row.entry.port.to_string(),
                query.trim_start_matches(':'),
                cx,
            ));
        let title = clipped()
            .flex_1()
            .text_color(ui.text)
            .when(ours, |this| this.font_weight(FontWeight::SEMIBOLD))
            .when(dimmed, |this| this.opacity(0.6))
            .child(highlighted(row.name.clone(), query, cx));
        let trailing = if busy {
            Some(StatusDot::new(TabStatus::Working).into_any_element())
        } else {
            (!hovered).then(|| self.render_tags(index, row, ours, context.slim, cx))
        };
        let body = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .child(title)
                    .children(trailing),
            )
            .child(self.render_detail(index, row, ours, context.slim, cx));
        let click_key = key;
        let click_row = row.clone();
        let frame = parts::row_frame(
            format!("ports-row-{index}"),
            metrics.dock_row_height(),
            self.is_selected(index),
            context.focused,
            cx,
        )
        .gap(metrics.spacing_sm())
        .pl(metrics.spacing_xs())
        .pr(metrics.spacing_sm())
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            // La salida de una fila puede llegar tras la entrada en otra.
            if *hovered || this.hovered == Some(index) {
                this.hovered = hovered.then_some(index);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.select(click_key.clone(), cx);
            window.focus(&this.focus, cx);
            if event.click_count() == 2 {
                this.run(click_row.clone(), RowAction::Open, window, cx);
            }
        }))
        .child(chip)
        .child(body)
        .when(hovered, |this| {
            this.child(self.render_row_actions(index, row, context.slim, cx))
        });
        let this = cx.entity().downgrade();
        let row = row.clone();
        div()
            .id(("ports-item", index))
            .flex_shrink_0()
            .child(frame)
            .context_menu(move |popup, _, _| menu::build(popup, this.clone(), row.clone()))
            .into_any_element()
    }

    /// Píldoras: origen técnico (contenedor, relé o distro), proyecto ajeno
    /// y alcance de red.
    fn render_tags(
        &self,
        index: usize,
        row: &PortRow,
        ours: bool,
        slim: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let mut tags = Vec::with_capacity(3);
        if let Some(container) = &row.container {
            tags.push(
                parts::tag(
                    if slim { "" } else { container.runtime },
                    Some(icons::CONTAINER),
                    Tone::Info,
                    cx,
                )
                .id(("ports-container", index))
                .tooltip(text_tooltip(format!(
                    "Contenedor «{}» ({})",
                    container.name, container.runtime
                ))),
            );
        } else if let Some(relay) = row.relay {
            tags.push(
                parts::tag(relay, None, Tone::Neutral, cx)
                    .id(("ports-relay", index))
                    .tooltip(text_tooltip(format!("{relay} reenvía este puerto"))),
            );
        } else if let Some(distro) = &row.distro {
            let label = if slim {
                "WSL".to_owned()
            } else {
                distro.clone()
            };
            tags.push(
                parts::tag(label, Some(icons::BRAND_LINUX), Tone::Info, cx)
                    .id(("ports-distro", index))
                    .tooltip(text_tooltip(format!("WSL · {distro}"))),
            );
        }
        if !slim
            && !ours
            && let Some(project) = &row.project_name
        {
            tags.push(
                parts::tag(project.clone(), None, Tone::Neutral, cx)
                    .id(("ports-project", index))
                    .tooltip(text_tooltip(format!("Proyecto {project}"))),
            );
        }
        if !row.entry.is_loopback_only() {
            let label = if slim { "" } else { "Red" };
            tags.push(
                parts::tag(label, Some(icons::WORLD), Tone::Warning, cx)
                    .flex_shrink_0()
                    .id(("ports-network", index))
                    .tooltip(text_tooltip(format!(
                        "Escucha en {}: accesible desde la red",
                        address(row)
                    ))),
            );
        } else if !slim {
            tags.push(
                parts::tag("Local", None, Tone::Neutral, cx)
                    .flex_shrink_0()
                    .id(("ports-network", index))
                    .tooltip(text_tooltip("Solo accesible desde esta máquina")),
            );
        }
        div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .children(tags)
            .into_any_element()
    }

    /// Segunda línea: PID (o stack del contenedor) y de dónde sale.
    fn render_detail(
        &self,
        index: usize,
        row: &PortRow,
        ours: bool,
        slim: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let query = self.filter.query();
        let foreign = row.project_name.clone().filter(|_| slim && !ours);
        let lead = match &row.container {
            Some(container) => clipped().child(highlighted(container.source.clone(), query, cx)),
            None => div()
                .flex_shrink_0()
                .child(format!("PID {}", row.entry.pid)),
        };
        let origin = if let Some(project) = foreign {
            clipped().child(project).into_any_element()
        } else if let Some(container) = &row.container {
            div()
                .flex_shrink_0()
                .child(format!("puerto {}", container.container_port))
                .into_any_element()
        } else if let Some(title) = &row.tab_title {
            let target = row.clone();
            div()
                .id(SharedString::from(format!("ports-terminal-{index}")))
                .flex()
                .min_w_0()
                .items_center()
                .gap(metrics.spacing_xxs())
                .rounded(metrics.radius_sm())
                .text_color(ui.muted)
                .cursor_pointer()
                .hover(|this| this.text_color(ui.accent))
                .tooltip(text_tooltip(format!("Ir a la terminal «{title}»")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.run(target.clone(), RowAction::GoToTerminal, window, cx);
                }))
                .child(
                    div().flex_shrink_0().child(
                        Icon::new(icons::TERMINAL)
                            .size(IconSize::Xs)
                            .color(ui.muted),
                    ),
                )
                .child(clipped().child(highlighted(title.clone(), query, cx)))
                .into_any_element()
        } else {
            clipped().child(address(row)).into_any_element()
        };
        div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(metrics.palette_meta_size())
            .text_color(ui.subtle)
            .child(lead)
            .child("·")
            .child(origin)
            .into_any_element()
    }

    /// Botones al pasar el ratón: abrir, copiar, logs o cerrar, y el menú.
    fn render_row_actions(
        &self,
        index: usize,
        row: &PortRow,
        slim: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let mut actions = vec![(
            "open",
            icons::EXTERNAL_LINK,
            "Abrir en el navegador · Enter",
            RowAction::Open,
        )];
        if !slim {
            actions.push((
                "copy",
                icons::DUPLICATE,
                "Copiar URL · Ctrl+C",
                RowAction::CopyUrl,
            ));
        }
        if row.container.is_some() {
            actions.push((
                "logs",
                icons::FILE_TEXT,
                "Ver logs del contenedor",
                RowAction::Logs,
            ));
        }
        if row.killable() {
            actions.push((
                "kill",
                icons::CIRCLE_X,
                "Cerrar el proceso… · Supr",
                RowAction::Kill,
            ));
        }
        let key = row.key();
        let buttons: Vec<_> = actions
            .into_iter()
            .map(|(name, icon, tooltip, action)| {
                let row = row.clone();
                let key = key.clone();
                parts::small_button(format!("ports-{name}-{index}"), icon, tooltip).on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select(key.clone(), cx);
                        window.focus(&this.focus, cx);
                        this.run(row.clone(), action, window, cx);
                    }),
                )
            })
            .collect();
        let more = parts::small_button(
            format!("ports-more-{index}"),
            icons::DOTS,
            "Más acciones · Shift+F10",
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.select(key.clone(), cx);
            this.open_keyboard_menu(window, cx);
        }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(theme::metrics(cx).hairline())
            .children(buttons)
            .child(more)
            .into_any_element()
    }
}
