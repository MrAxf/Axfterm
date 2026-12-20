//! Filosofía común de los menús desplegables y contextuales.
//!
//! Todos los menús de Axfterm son el `PopupMenu` de gpui-kit (teclado, foco,
//! posición y submenús), pero sus filas se construyen siempre con
//! [`MenuEntry`]: icono a la izquierda, etiqueta y atajo a la derecha, en
//! texto sutil. Así ningún menú escribe el atajo dentro de la etiqueta
//! («Abrir  (Enter)») ni mezcla filas con y sin icono.

use std::rc::Rc;

use crate::gpui::component::Icon as KitIcon;
use crate::gpui::component::menu::{PopupMenu, PopupMenuItem};
use crate::gpui::{
    Action, App, ClickEvent, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Window, div,
};
use crate::theme;

use super::ClickHandler;

/// Una fila de menú.
#[expect(
    missing_debug_implementations,
    reason = "components con callbacks no derivan Debug"
)]
pub struct MenuEntry {
    label: SharedString,
    icon: Option<&'static str>,
    keys: Option<SharedString>,
    action: Option<Box<dyn Action>>,
    disabled: bool,
    checked: bool,
    handler: Option<ClickHandler>,
}

impl MenuEntry {
    /// Fila con su etiqueta.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            keys: None,
            action: None,
            disabled: false,
            checked: false,
            handler: None,
        }
    }

    /// Cambia la etiqueta.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Icono (ruta del catálogo [`crate::icons`]).
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Atajo visible a la derecha, ya formateado («Ctrl+Shift+W», «Enter»).
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }

    /// Atajo opcional.
    pub fn keys_opt(mut self, keys: Option<impl Into<SharedString>>) -> Self {
        self.keys = keys.map(Into::into);
        self
    }

    /// Acción que se despacha al elegir la fila si no hay `on_click`.
    pub fn action(mut self, action: Box<dyn Action>) -> Self {
        self.action = Some(action);
        self
    }

    /// Deshabilita la fila.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Marca la fila como la opción vigente.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Qué hace la fila.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.handler = Some(Rc::new(handler));
        self
    }
}

impl From<MenuEntry> for PopupMenuItem {
    fn from(entry: MenuEntry) -> Self {
        let MenuEntry {
            label,
            icon,
            keys,
            action,
            disabled,
            checked,
            handler,
        } = entry;
        // Sin atajo propio pero con acción: el kit busca su binding y lo pinta
        // a la derecha, como hace esta fila con `keys`.
        let action = match (keys.is_none(), action) {
            (true, Some(action)) => {
                let mut item = PopupMenuItem::new(label)
                    .action(action)
                    .disabled(disabled)
                    .checked(checked);
                if let Some(icon) = icon {
                    item = item.icon(KitIcon::default().path(icon));
                }
                if let Some(handler) = handler {
                    item = item.on_click(move |event, window, cx| handler(event, window, cx));
                }
                return item;
            }
            (_, action) => action,
        };
        // Etiqueta y atajo en una sola fila; el kit pone el icono delante.
        let mut item = PopupMenuItem::element(move |_, cx| {
            let state = theme::state(cx);
            let ui = state.theme.ui;
            let metrics = state.metrics;
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(metrics.spacing_lg())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(label.clone()),
                )
                .children(keys.clone().map(|keys| {
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.text_xs())
                        .text_color(ui.subtle)
                        .whitespace_nowrap()
                        .child(keys)
                        .into_any_element()
                }))
        })
        .disabled(disabled)
        .checked(checked);
        if let Some(icon) = icon {
            item = item.icon(KitIcon::default().path(icon));
        }
        if let Some(action) = action {
            item = item.action(action);
        }
        if let Some(handler) = handler {
            item = item.on_click(move |event, window, cx| handler(event, window, cx));
        }
        item
    }
}

/// Construcción de menús con [`MenuEntry`].
pub trait PopupMenuExt: Sized {
    /// Añade una fila.
    fn entry(self, entry: MenuEntry) -> Self;

    /// Cabecera de sección (texto sutil, no elegible).
    fn section(self, label: impl Into<SharedString>) -> Self;
}

impl PopupMenuExt for PopupMenu {
    fn entry(self, entry: MenuEntry) -> Self {
        self.item(entry)
    }

    fn section(self, label: impl Into<SharedString>) -> Self {
        self.label(label)
    }
}
