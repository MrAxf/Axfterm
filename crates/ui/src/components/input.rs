//! Campo de texto: envoltorio de `Input` de gpui-kit con tamaños del sistema.

use crate::gpui::component::Sizable as _;
use crate::gpui::component::input::{Input, InputState, Textarea, TextareaState};
use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{App, Entity, IntoElement, RenderOnce, Styled as _, Window};
use crate::theme;

use super::ControlSize;
use super::icon::{Icon, IconSize};

/// Campo de texto de una o varias líneas.
#[derive(Debug, IntoElement)]
pub struct TextField {
    state: Entity<InputState>,
    size: ControlSize,
    appearance: bool,
    cleanable: bool,
    prefix_icon: Option<&'static str>,
    aria_label: Option<&'static str>,
    full_width: bool,
    mask_toggle: bool,
}

impl TextField {
    /// Crea un campo para un `InputState`.
    pub fn new(state: Entity<InputState>) -> Self {
        Self {
            state,
            size: ControlSize::Sm,
            appearance: true,
            cleanable: false,
            prefix_icon: None,
            aria_label: None,
            full_width: false,
            mask_toggle: false,
        }
    }

    /// Botón para mostrar u ocultar un campo enmascarado (contraseñas). El
    /// enmascarado se pide al crear el estado: `InputState::masked(true)`.
    pub fn mask_toggle(mut self) -> Self {
        self.mask_toggle = true;
        self
    }

    /// Tamaño del control.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Sin borde ni fondo (renombrado inline).
    pub fn borderless(mut self) -> Self {
        self.appearance = false;
        self
    }

    /// Botón para limpiar el contenido.
    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.cleanable = cleanable;
        self
    }

    /// Icono decorativo al inicio del campo.
    pub fn prefix_icon(mut self, path: &'static str) -> Self {
        self.prefix_icon = Some(path);
        self
    }

    /// Nombre accesible del campo.
    pub fn aria_label(mut self, label: &'static str) -> Self {
        self.aria_label = Some(label);
        self
    }

    /// Ocupa todo el ancho disponible.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui = theme::state(cx).theme.ui;
        Input::new(&self.state)
            .appearance(self.appearance)
            .cleanable(self.cleanable)
            .with_size(self.size.kit_size())
            .when(self.full_width, |input| input.w_full())
            .when(self.mask_toggle, |input| input.mask_toggle())
            .when_some(self.aria_label, |input, label| input.aria_label(label))
            .when_some(self.prefix_icon, |input, path| {
                input.prefix(Icon::new(path).size(IconSize::Sm).color(ui.muted))
            })
    }
}

/// Campo de varias líneas: envoltorio de `Textarea` de gpui-kit con los
/// tamaños del sistema. Crea el estado con
/// `TextareaState::new(window, cx).auto_grow(min, max)`.
#[derive(Debug, IntoElement)]
pub struct TextArea {
    state: Entity<TextareaState>,
    size: ControlSize,
    appearance: bool,
    aria_label: Option<&'static str>,
}

impl TextArea {
    /// Crea un campo para un `TextareaState`.
    pub fn new(state: Entity<TextareaState>) -> Self {
        Self {
            state,
            size: ControlSize::Sm,
            appearance: true,
            aria_label: None,
        }
    }

    /// Tamaño del texto del control.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Sin borde ni fondo: la caja la pone quien lo usa.
    pub fn borderless(mut self) -> Self {
        self.appearance = false;
        self
    }

    /// Nombre accesible del campo.
    pub fn aria_label(mut self, label: &'static str) -> Self {
        self.aria_label = Some(label);
        self
    }
}

impl RenderOnce for TextArea {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        Textarea::new(&self.state)
            .appearance(self.appearance)
            .with_size(self.size.kit_size())
            .w_full()
            .when_some(self.aria_label, |input, label| input.aria_label(label))
    }
}
