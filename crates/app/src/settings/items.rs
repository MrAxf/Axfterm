//! Tarjetas ordenables de perfiles y reglas: asa, contenido, editar y menú
//! «⋯». Se reordenan arrastrando o con Alt+↑/↓ sobre la enfocada, y el
//! editor se despliega dentro de la tarjeta.

use axf_config::ProfileId;
use axf_ui::components::{
    ControlSize, Icon, IconButton, IconSize, MenuEntry, PopupMenuExt as _, text_tooltip,
};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, AppContext as _, Context, DragMoveEvent, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::draft::changes::{ListKind, Target};
use super::fields::active_fill;
use super::{Confirm, SettingsView};
use crate::panes::drag::DragGhost;

/// Tarjeta en arrastre.
#[derive(Clone, Debug)]
pub(super) struct ItemDrag {
    kind: ListKind,
    id: String,
    title: SharedString,
    icon: &'static str,
}

/// Destino bajo el puntero: antes o después de la tarjeta `index`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ItemDrop {
    kind: ListKind,
    index: usize,
    after: bool,
}

/// Posición final de lo que estaba en `from` al soltarlo antes (o después)
/// de `anchor`; `None` si no se mueve.
fn landing(from: usize, anchor: usize, after: bool) -> Option<usize> {
    let slot = anchor + usize::from(after);
    let to = if from < slot { slot - 1 } else { slot };
    (to != from).then_some(to)
}

/// Contenido de una tarjeta.
pub(super) struct Item {
    pub(super) kind: ListKind,
    pub(super) id: String,
    pub(super) index: usize,
    pub(super) count: usize,
    pub(super) title: SharedString,
    pub(super) icon: &'static str,
    /// Perfil predeterminado: no se puede borrar.
    pub(super) is_default: bool,
    pub(super) body: AnyElement,
}

/// Orden del menú «⋯».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemAction {
    MakeDefault,
    Duplicate,
    Up,
    Down,
    Delete,
}

impl SettingsView {
    /// Tarjeta de un perfil o de una regla propia.
    pub(super) fn item_card(
        &mut self,
        item: Item,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let Item {
            kind,
            id,
            index,
            count,
            title,
            icon,
            is_default,
            body,
        } = item;
        let key = format!("{kind:?}-{id}");
        let target = match kind {
            ListKind::Profiles => Target::Profile(id.clone()),
            ListKind::Rules => Target::Rule(id.clone()),
        };
        let open = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.is(kind, Some(&id)));
        let editor = open.then(|| self.render_editor(window, cx)).flatten();
        let focus = self
            .item_focus
            .entry(key.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let focused = focus.is_focused(window);
        let drop = self
            .item_drop
            .filter(|drop| drop.kind == kind && drop.index == index && cx.has_active_drag());
        let drag = ItemDrag {
            kind,
            id: id.clone(),
            title,
            icon,
        };
        let (keys_id, edit_id) = (id.clone(), id.clone());
        // Enter sobre un botón de la tarjeta es suyo, no de la tarjeta.
        let own = focus.clone();
        let head = div()
            .id(SharedString::from(format!("settings-item-head-{key}")))
            .track_focus(&focus)
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.font_size * 3.3)
            .pl(metrics.spacing_xs())
            .pr(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                let action = match (keystroke.key.as_str(), keystroke.modifiers.alt) {
                    ("up", true) if index > 0 => ItemAction::Up,
                    ("down", true) if index + 1 < count => ItemAction::Down,
                    ("enter", false) if this.editor.is_none() && own.is_focused(window) => {
                        this.edit_item(kind, &keys_id, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    _ => return,
                };
                this.run_item(kind, &keys_id, index, action, window, cx);
                cx.stop_propagation();
            }))
            .when(!open, |this| {
                this.on_drag(drag, |drag, _, _, cx| {
                    cx.new(|_| DragGhost::new(drag.title.clone(), drag.icon))
                })
            })
            .child(
                div()
                    .id(SharedString::from(format!("settings-item-grip-{key}")))
                    .flex_shrink_0()
                    .cursor_grab()
                    .tooltip(text_tooltip("Arrastra o Alt+↑/↓"))
                    .child(Icon::new(icons::GRIP).size(IconSize::Sm).color(ui.subtle)),
            )
            .child(body)
            .child(
                IconButton::new(format!("settings-item-edit-{key}"), icons::RENAME)
                    .size(ControlSize::Xs)
                    .tooltip("Editar")
                    .aria_label("Editar")
                    .disabled(self.editor.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_item(kind, &edit_id, window, cx);
                    })),
            )
            .child(item_menu(kind, id, index, count, is_default, cx));
        self.anchored(
            div().id(SharedString::from(format!("settings-item-{key}"))),
            &target,
        )
        .relative()
        .rounded(metrics.radius_lg())
        .border_1()
        .map(|this| {
            if open {
                this.bg(active_fill(ui))
                    .border_color(ui.accent_muted)
                    .shadow(vec![metrics.focus_glow(ui.glow)])
            } else {
                this.bg(ui.background.opacity(0.55))
                    .border_color(if focused { ui.accent_muted } else { ui.divider })
                    .hover(|this| this.border_color(ui.border))
            }
        })
        .on_drag_move(
            cx.listener(move |this, event: &DragMoveEvent<ItemDrag>, _, cx| {
                this.hover_item(event, kind, index, cx);
            }),
        )
        .children(self.flash_layer(&target, cx))
        .child(head)
        .children(editor)
        .when_some(drop, |this, drop| {
            // Línea de inserción, en el hueco entre tarjetas.
            let line = div()
                .absolute()
                .left_0()
                .right_0()
                .h(metrics.spacing_xxs())
                .rounded(metrics.radius_full())
                .bg(ui.accent);
            this.child(if drop.after {
                line.bottom(-metrics.spacing_xs())
            } else {
                line.top(-metrics.spacing_xs())
            })
        })
        .into_any_element()
    }

    /// Lista de tarjetas: recibe lo que se suelta.
    pub(super) fn item_list(
        &self,
        id: &'static str,
        cards: Vec<AnyElement>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        div()
            .id(id)
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .on_drop(cx.listener(|this, drag: &ItemDrag, _, cx| this.drop_item(drag, cx)))
            .children(cards)
            .into_any_element()
    }

    fn position(&self, kind: ListKind, id: &str) -> Option<usize> {
        let config = self.draft.config();
        match kind {
            ListKind::Profiles => config.profiles.iter().position(|p| p.id.as_str() == id),
            ListKind::Rules => config.files.rules.iter().position(|rule| rule.id == id),
        }
    }

    fn hover_item(
        &mut self,
        event: &DragMoveEvent<ItemDrag>,
        kind: ListKind,
        index: usize,
        cx: &mut Context<'_, Self>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            return;
        }
        let drag = event.drag(cx);
        let after = position.y > event.bounds.center().y;
        let target = (drag.kind == kind)
            .then(|| self.position(kind, &drag.id))
            .flatten()
            .and_then(|from| landing(from, index, after))
            .map(|_| ItemDrop { kind, index, after });
        if self.item_drop != target {
            self.item_drop = target;
            cx.notify();
        }
    }

    fn drop_item(&mut self, drag: &ItemDrag, cx: &mut Context<'_, Self>) {
        if let Some(drop) = self.item_drop.take().filter(|drop| drop.kind == drag.kind)
            && let Some(from) = self.position(drag.kind, &drag.id)
            && let Some(to) = landing(from, drop.index, drop.after)
        {
            self.draft.move_item(drag.kind, &drag.id, to);
        }
        cx.notify();
    }

    fn edit_item(
        &mut self,
        kind: ListKind,
        id: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match kind {
            ListKind::Profiles => self.edit_profile(&ProfileId::new(id), window, cx),
            ListKind::Rules => self.edit_rule(id, window, cx),
        }
    }

    fn run_item(
        &mut self,
        kind: ListKind,
        id: &str,
        index: usize,
        action: ItemAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match action {
            ItemAction::MakeDefault => self.draft.set_default_profile(&ProfileId::new(id)),
            ItemAction::Duplicate => match self.duplicate(kind, id) {
                Ok(target) => self.highlight(target, window, cx),
                Err(message) => self.report(Err(message), cx),
            },
            ItemAction::Up => self.draft.move_item(kind, id, index.saturating_sub(1)),
            ItemAction::Down => self.draft.move_item(kind, id, index + 1),
            ItemAction::Delete if kind == ListKind::Profiles => {
                self.confirm = Some(Confirm::DeleteProfile(ProfileId::new(id)));
            }
            ItemAction::Delete => {
                self.draft.delete_rule(id);
                self.drop_stale_editor(window, cx);
            }
        }
        cx.notify();
    }

    fn duplicate(&mut self, kind: ListKind, id: &str) -> Result<Target, String> {
        match kind {
            ListKind::Profiles => self
                .draft
                .duplicate_profile(&ProfileId::new(id))
                .map(|id| Target::Profile(id.to_string())),
            ListKind::Rules => {
                let rule = self
                    .draft
                    .rule(id)
                    .cloned()
                    .ok_or_else(|| format!("La regla «{id}» ya no existe."))?;
                self.draft.copy_rule(&rule, " (copia)").map(Target::Rule)
            }
        }
    }
}

/// Menú «⋯» de una tarjeta.
fn item_menu(
    kind: ListKind,
    id: String,
    index: usize,
    count: usize,
    is_default: bool,
    cx: &Context<'_, SettingsView>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let button = SharedString::from(format!("settings-item-menu-{kind:?}-{id}"));
    KitButton::new(button)
        .icon(KitIcon::default().path(icons::DOTS))
        .ghost()
        .xsmall()
        .tooltip("Más acciones")
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            let entry = |label: &'static str, icon: &'static str, action: ItemAction| {
                let (view, id) = (view.clone(), id.clone());
                MenuEntry::new(label)
                    .icon(icon)
                    .on_click(move |_, window, cx| {
                        view.update(cx, |this, cx| {
                            this.run_item(kind, &id, index, action, window, cx);
                        })
                        .ok();
                    })
            };
            let menu = if kind == ListKind::Profiles {
                menu.entry(
                    entry(
                        "Usar como predeterminado",
                        icons::CIRCLE_CHECK,
                        ItemAction::MakeDefault,
                    )
                    .disabled(is_default),
                )
            } else {
                menu
            };
            let delete = match (kind, is_default) {
                (ListKind::Profiles, true) => "Borrar (es el predeterminado)",
                (ListKind::Profiles, false) => "Borrar…",
                (ListKind::Rules, _) => "Borrar",
            };
            menu.entry(entry("Duplicar", icons::DUPLICATE, ItemAction::Duplicate))
                .separator()
                .entry(
                    entry("Subir", icons::CHEVRON_UP, ItemAction::Up)
                        .keys("Alt+↑")
                        .disabled(index == 0),
                )
                .entry(
                    entry("Bajar", icons::CHEVRON_DOWN, ItemAction::Down)
                        .keys("Alt+↓")
                        .disabled(index + 1 == count),
                )
                .separator()
                .entry(entry(delete, icons::TRASH, ItemAction::Delete).disabled(is_default))
        })
        .into_any_element()
}

/// Icono de una tarjeta en su recuadro.
pub(super) fn item_icon(icon: &'static str, cx: &Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex_shrink_0()
        .size(metrics.control_height_md())
        .flex()
        .items_center()
        .justify_center()
        .rounded(metrics.radius_md())
        .bg(ui.ghost_hover)
        .child(
            Icon::new(icon)
                .size(IconSize::Md)
                .color(axf_ui::brand::icon_color(icon, ui.muted)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_lands_where_the_line_is() {
        // [a, b, c, d]: «a» después de «c» queda tercera.
        assert_eq!(landing(0, 2, true), Some(2));
        assert_eq!(landing(0, 2, false), Some(1));
        assert_eq!(landing(3, 0, false), Some(0));
        assert_eq!(landing(3, 0, true), Some(1));
    }

    #[test]
    fn dropping_next_to_itself_does_nothing() {
        assert_eq!(landing(1, 1, false), None);
        assert_eq!(landing(1, 1, true), None);
        assert_eq!(landing(1, 0, true), None);
        assert_eq!(landing(1, 2, false), None);
    }
}
