//! Grupo de paneles: pinta el `PaneTree` del proyecto actual con divisores
//! redimensionables y delega cada hoja en su `PaneView` (tira de pestañas +
//! terminal). Los paneles de los demás proyectos conservan su vista sin
//! pintarse; sus terminales viven en el modelo y siguen en marcha.

pub(crate) mod drag;
pub(crate) mod drop_zone;
mod pane;
mod tab_geometry;
mod tab_peek;
mod tab_scroll;
mod tab_strip;
mod welcome;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Bounds, ClickEvent, Context, DragMoveEvent, Entity,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};
use axf_ui::theme;
use axf_workspace::{Branch, PaneId, PaneTree, SplitAxis};

use crate::model::AppModel;
use drag::{DragGhost, SplitDrag};
use pane::PaneView;

/// Vista del área central.
pub(crate) struct PaneGroupView {
    model: Entity<AppModel>,
    panes: HashMap<PaneId, Entity<PaneView>>,
    /// Límites de cada split en el último frame, por ruta.
    split_bounds: Rc<RefCell<HashMap<Vec<Branch>, Bounds<Pixels>>>>,
}

impl std::fmt::Debug for PaneGroupView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneGroupView")
            .field("panes", &self.panes.len())
            .finish_non_exhaustive()
    }
}

impl PaneGroupView {
    pub(crate) fn new(model: Entity<AppModel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            panes: HashMap::new(),
            split_bounds: Rc::default(),
        }
    }

    fn pane_view(&mut self, pane: PaneId, cx: &mut Context<'_, Self>) -> Entity<PaneView> {
        let model = self.model.clone();
        self.panes
            .entry(pane)
            .or_insert_with(|| cx.new(|cx| PaneView::new(pane, model, cx)))
            .clone()
    }

    /// Enfoca la bienvenida del panel actual; `false` si tiene una pestaña.
    pub(crate) fn focus_welcome(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let pane = self.model.read(cx).workspace.focused().pane;
        self.pane_view(pane, cx)
            .update(cx, |view, cx| view.focus_welcome(window, cx))
    }

    fn render_node(
        &mut self,
        node: &PaneTree,
        path: Vec<Branch>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        match node {
            PaneTree::Leaf(pane) => self.pane_view(*pane, cx).into_any_element(),
            PaneTree::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let axis = *axis;
                let mut first_path = path.clone();
                first_path.push(Branch::First);
                let mut second_path = path.clone();
                second_path.push(Branch::Second);
                let first = self.render_node(first, first_path, cx);
                let second = self.render_node(second, second_path, cx);
                let first_wrap = div()
                    .map(|this| match axis {
                        SplitAxis::Horizontal => this.h_full().w(relative(*ratio)),
                        SplitAxis::Vertical => this.w_full().h(relative(*ratio)),
                    })
                    .flex_shrink_0()
                    .min_w_0()
                    .min_h_0()
                    .child(first);
                let second_wrap = div().flex_1().min_w_0().min_h_0().child(second);
                let bounds = Rc::clone(&self.split_bounds);
                let key = path.clone();
                div()
                    .flex()
                    .size_full()
                    .map(|this| match axis {
                        SplitAxis::Horizontal => this.flex_row(),
                        SplitAxis::Vertical => this.flex_col(),
                    })
                    .on_prepaint(move |value, _, _| {
                        bounds.borrow_mut().insert(key.clone(), value);
                    })
                    .child(first_wrap)
                    .child(self.render_divider(path, axis, cx))
                    .child(second_wrap)
                    .into_any_element()
            }
        }
    }

    fn render_divider(
        &mut self,
        path: Vec<Branch>,
        axis: SplitAxis,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let id: String = path
            .iter()
            .map(|branch| match branch {
                Branch::First => '0',
                Branch::Second => '1',
            })
            .collect();
        let reset_path = path.clone();
        // El divisor es el canal de chrome entre tarjetas: invisible en reposo,
        // con una línea de acento al pasar el ratón.
        let group = format!("split-{id}");
        let line = div()
            .rounded(metrics.radius_full())
            .map(|this| match axis {
                SplitAxis::Horizontal => this.w(metrics.splitter()).h(relative(0.6)),
                SplitAxis::Vertical => this.h(metrics.splitter()).w(relative(0.6)),
            })
            .group_hover(group.clone(), |this| this.bg(ui.accent_muted));
        div()
            .id(format!("split-{id}"))
            .group(group)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .map(|this| match axis {
                SplitAxis::Horizontal => {
                    this.w(metrics.splitter_hit()).h_full().cursor_col_resize()
                }
                SplitAxis::Vertical => this.h(metrics.splitter_hit()).w_full().cursor_row_resize(),
            })
            .child(line)
            .on_drag(SplitDrag { path, axis }, |_, _, _, cx| {
                cx.new(|_| DragGhost::empty())
            })
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SplitDrag>, _, cx| {
                    let drag = event.drag(cx).clone();
                    let Some(bounds) = this.split_bounds.borrow().get(&drag.path).copied() else {
                        return;
                    };
                    let ratio = match drag.axis {
                        SplitAxis::Horizontal if bounds.size.width > px(0.0) => {
                            (event.event.position.x - bounds.left()) / bounds.size.width
                        }
                        SplitAxis::Vertical if bounds.size.height > px(0.0) => {
                            (event.event.position.y - bounds.top()) / bounds.size.height
                        }
                        _ => return,
                    };
                    this.model
                        .update(cx, |model, cx| model.set_split_ratio(&drag.path, ratio, cx));
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.model
                        .update(cx, |model, cx| model.set_split_ratio(&reset_path, 0.5, cx));
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element()
    }
}

impl Render for PaneGroupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let workspace = &self.model.read(cx).workspace;
        let layout = workspace.layout().clone();
        self.panes.retain(|pane, _| workspace.pane(*pane).is_some());
        // Se rellena al pintar: las rutas del layout anterior ya no valen.
        self.split_bounds.borrow_mut().clear();
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.render_node(&layout, Vec::new(), cx))
    }
}
