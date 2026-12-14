//! Orden de las secciones del raíl: se arrastran con el ratón o se mueven
//! con `dock.move_panel_up/down`. El orden se guarda en la sesión por id.
//!
//! La aritmética es pura ([`normalize_order`], [`moved`], [`step`]); la vista
//! recuerda el destino bajo el puntero, pinta la línea de inserción y aplica
//! el movimiento al soltar.

use axf_ui::gpui::{Context, DragMoveEvent, SharedString};

use super::{DockPanel, PANELS, RightDockView};

/// Sección del raíl en arrastre.
#[derive(Clone, Debug)]
pub(super) struct DockPanelDrag {
    pub(super) panel: DockPanel,
    pub(super) label: SharedString,
    pub(super) icon: &'static str,
}

/// Destino bajo el puntero: soltar `panel` antes o después de `anchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RailDrop {
    pub(super) panel: DockPanel,
    pub(super) anchor: DockPanel,
    pub(super) after: bool,
}

/// Orden efectivo a partir de los ids de la sesión: descarta los
/// desconocidos o repetidos y añade al final los que falten, en el orden
/// predeterminado.
pub(crate) fn normalize_order(ids: &[String]) -> Vec<DockPanel> {
    let mut order: Vec<DockPanel> = Vec::with_capacity(PANELS.len());
    for panel in ids.iter().filter_map(|id| DockPanel::from_id(id)) {
        if !order.contains(&panel) {
            order.push(panel);
        }
    }
    for (panel, ..) in PANELS {
        if !order.contains(panel) {
            order.push(*panel);
        }
    }
    order
}

/// Orden tras soltar `panel` antes (o después) de `anchor`; `None` si no
/// cambia nada.
pub(super) fn moved(
    order: &[DockPanel],
    panel: DockPanel,
    anchor: DockPanel,
    after: bool,
) -> Option<Vec<DockPanel>> {
    if panel == anchor {
        return None;
    }
    let mut next: Vec<DockPanel> = order.iter().copied().filter(|p| *p != panel).collect();
    let at = next.iter().position(|p| *p == anchor)?;
    next.insert(if after { at + 1 } else { at }, panel);
    (next != order).then_some(next)
}

/// Orden tras mover `panel` una posición; `None` si ya está en el borde.
pub(super) fn step(order: &[DockPanel], panel: DockPanel, down: bool) -> Option<Vec<DockPanel>> {
    let index = order.iter().position(|p| *p == panel)?;
    let anchor = if down {
        *order.get(index + 1)?
    } else {
        *order.get(index.checked_sub(1)?)?
    };
    moved(order, panel, anchor, down)
}

impl RightDockView {
    /// Actualiza el destino si el puntero está sobre la sección `anchor`.
    pub(super) fn hover_rail(
        &mut self,
        event: &DragMoveEvent<DockPanelDrag>,
        anchor: DockPanel,
        cx: &mut Context<'_, Self>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            return;
        }
        let panel = event.drag(cx).panel;
        let after = position.y > event.bounds.center().y;
        let order = self.model.read(cx).dock_order();
        let target = moved(&order, panel, anchor, after).map(|_| RailDrop {
            panel,
            anchor,
            after,
        });
        if self.rail_drop != target {
            self.rail_drop = target;
            cx.notify();
        }
    }

    /// El puntero salió de las secciones: sin destino.
    pub(super) fn leave_rail(
        &mut self,
        event: &DragMoveEvent<DockPanelDrag>,
        cx: &mut Context<'_, Self>,
    ) {
        if !event.bounds.contains(&event.event.position) && self.rail_drop.take().is_some() {
            cx.notify();
        }
    }

    /// Aplica el destino vigente si corresponde a la sección soltada.
    pub(super) fn drop_rail(&mut self, panel: DockPanel, cx: &mut Context<'_, Self>) {
        let Some(target) = self.rail_drop.take() else {
            return;
        };
        if target.panel == panel {
            self.model.update(cx, |model, cx| {
                let order = model.dock_order();
                if let Some(next) = moved(&order, target.panel, target.anchor, target.after) {
                    model.set_dock_order(&next, cx);
                }
            });
        }
        cx.notify();
    }

    /// Mueve la sección activa una posición en el raíl.
    pub(crate) fn move_active_panel(&mut self, down: bool, cx: &mut Context<'_, Self>) {
        self.model.update(cx, |model, cx| {
            let order = model.dock_order();
            if let Some(next) = step(&order, model.dock_panel(), down) {
                model.set_dock_order(&next, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DockPanel::{Containers, Explorer, Git, Ports};

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn normalizes_session_order() {
        assert_eq!(normalize_order(&[]), [Explorer, Containers, Ports, Git]);
        assert_eq!(
            normalize_order(&ids(&["git", "nope", "git", "ports"])),
            [Git, Ports, Explorer, Containers]
        );
    }

    #[test]
    fn drops_before_and_after() {
        let order = [Explorer, Containers, Ports, Git];
        assert_eq!(
            moved(&order, Git, Explorer, false),
            Some(vec![Git, Explorer, Containers, Ports])
        );
        assert_eq!(
            moved(&order, Explorer, Ports, true),
            Some(vec![Containers, Ports, Explorer, Git])
        );
        assert_eq!(moved(&order, Git, Git, true), None);
        // Soltar justo donde ya está no cambia nada.
        assert_eq!(moved(&order, Containers, Explorer, true), None);
        assert_eq!(moved(&order, Containers, Ports, false), None);
    }

    #[test]
    fn steps_stop_at_the_edges() {
        let order = [Explorer, Containers, Ports, Git];
        assert_eq!(step(&order, Explorer, false), None);
        assert_eq!(step(&order, Git, true), None);
        assert_eq!(
            step(&order, Ports, false),
            Some(vec![Explorer, Ports, Containers, Git])
        );
        assert_eq!(
            step(&order, Explorer, true),
            Some(vec![Containers, Explorer, Ports, Git])
        );
    }
}
