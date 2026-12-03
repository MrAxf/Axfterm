//! Cargas de arrastre (pestañas y divisores) y su fantasma visual, que
//! reutiliza también el explorador de archivos.

use axf_ui::components::{Icon, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
};
use axf_ui::theme;
use axf_workspace::{Branch, SplitAxis, TabId};

/// Pestaña en arrastre.
#[derive(Clone, Debug)]
pub(crate) struct TabDrag {
    pub(crate) tab: TabId,
    pub(crate) title: SharedString,
    pub(crate) icon: &'static str,
}

/// Divisor de split en arrastre.
#[derive(Clone, Debug)]
pub(crate) struct SplitDrag {
    pub(crate) path: Vec<Branch>,
    pub(crate) axis: SplitAxis,
}

/// Fantasma que sigue al puntero mientras se arrastra una pestaña.
#[derive(Debug)]
pub(crate) struct DragGhost {
    title: SharedString,
    icon: Option<&'static str>,
}

impl DragGhost {
    pub(crate) fn tab(drag: &TabDrag) -> Self {
        Self {
            title: drag.title.clone(),
            icon: Some(drag.icon),
        }
    }

    /// Fantasma con icono y título (archivos del explorador).
    pub(crate) fn new(title: impl Into<SharedString>, icon: &'static str) -> Self {
        Self {
            title: title.into(),
            icon: Some(icon),
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            title: SharedString::default(),
            icon: None,
        }
    }
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if self.icon.is_none() && self.title.is_empty() {
            return div();
        }
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_sm())
            .h(metrics.tab_height())
            .rounded(metrics.radius_md())
            .bg(ui.surface_raised)
            .border_1()
            .border_color(ui.border_strong)
            .text_color(ui.text)
            .text_size(metrics.palette_label_size())
            .opacity(0.92)
            .when_some(self.icon, |this, icon| {
                this.child(Icon::new(icon).size(IconSize::Sm).color(ui.muted))
            })
            .child(self.title.clone())
    }
}
