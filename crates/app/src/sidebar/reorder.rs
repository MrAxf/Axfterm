//! Reordenación de la sidebar: proyectos entre sí y terminales dentro de su
//! proyecto, arrastrando con el ratón o con Alt+↑/↓.
//!
//! La decisión de qué movimiento corresponde a cada posición es pura
//! ([`resolve`]); la vista solo recuerda el destino bajo el puntero, pinta el
//! indicador de inserción y aplica el movimiento al soltar.

use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, DragMoveEvent, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    div,
};
use axf_ui::theme;
use axf_workspace::{ProjectId, TabId};

use super::SidebarView;
use super::rows::{RowKey, SidebarFilter, SidebarRow};
use crate::panes::drag::DragGhost;

/// Proyecto en arrastre.
#[derive(Clone, Debug)]
pub(crate) struct ProjectDrag {
    pub(crate) project: ProjectId,
    pub(crate) name: SharedString,
    pub(crate) icon: &'static str,
}

/// Tarjeta de terminal en arrastre (solo se suelta en su proyecto).
#[derive(Clone, Debug)]
pub(crate) struct CardDrag {
    pub(crate) tab: TabId,
    pub(crate) project: ProjectId,
    pub(crate) title: SharedString,
    pub(crate) icon: &'static str,
}

/// Qué se arrastra, sin los datos del fantasma.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dragged {
    Project(ProjectId),
    Tab { tab: TabId, project: ProjectId },
}

/// Movimiento a aplicar al modelo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    Project {
        project: ProjectId,
        anchor: ProjectId,
        after: bool,
    },
    Tab {
        tab: TabId,
        anchor: TabId,
        after: bool,
    },
}

/// Línea de inserción: arriba o abajo de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marker {
    pub(crate) row: RowKey,
    pub(crate) after: bool,
}

/// Destino vigente bajo el puntero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DropTarget {
    pub(crate) dragged: Dragged,
    pub(crate) action: Move,
    pub(crate) marker: Marker,
}

fn project_of(row: &SidebarRow) -> ProjectId {
    match row {
        SidebarRow::Project { id, .. } => *id,
        SidebarRow::Tab { project, .. } => *project,
    }
}

/// Decide el movimiento al soltar `dragged` sobre `row` (en su mitad
/// inferior si `lower`). `None` si ahí no se puede soltar.
///
/// - Un proyecto sobre su cabecera (mitad superior) va delante; en cualquier
///   otra fila de su bloque, detrás del bloque entero.
/// - Una terminal solo se mueve dentro de su proyecto: sobre otra tarjeta va
///   delante o detrás; sobre la cabecera, al principio.
pub(crate) fn resolve(
    dragged: Dragged,
    row: RowKey,
    lower: bool,
    rows: &[SidebarRow],
) -> Option<DropTarget> {
    let index = rows.iter().position(|candidate| candidate.key() == row)?;
    let target = &rows[index];
    let target_project = project_of(target);
    let (action, marker) = match dragged {
        Dragged::Project(project) => {
            if project == target_project {
                return None;
            }
            let after = !matches!(target, SidebarRow::Project { .. }) || lower;
            let marker_row = if after {
                // Última fila visible del bloque del proyecto destino.
                rows[index..]
                    .iter()
                    .take_while(|candidate| project_of(candidate) == target_project)
                    .last()
                    .map_or(row, SidebarRow::key)
            } else {
                row
            };
            (
                Move::Project {
                    project,
                    anchor: target_project,
                    after,
                },
                Marker {
                    row: marker_row,
                    after,
                },
            )
        }
        Dragged::Tab { tab, project } => {
            if project != target_project {
                return None;
            }
            match target {
                SidebarRow::Tab { entry, .. } => {
                    if entry.tab == tab {
                        return None;
                    }
                    (
                        Move::Tab {
                            tab,
                            anchor: entry.tab,
                            after: lower,
                        },
                        Marker { row, after: lower },
                    )
                }
                SidebarRow::Project { .. } => {
                    let first = rows.get(index + 1).and_then(|next| match next {
                        SidebarRow::Tab { entry, project, .. } if *project == target_project => {
                            Some(entry.tab)
                        }
                        _ => None,
                    })?;
                    if first == tab {
                        return None;
                    }
                    (
                        Move::Tab {
                            tab,
                            anchor: first,
                            after: false,
                        },
                        Marker { row, after: true },
                    )
                }
            }
        }
    };
    Some(DropTarget {
        dragged,
        action,
        marker,
    })
}

/// Movimiento de una posición con el teclado para la fila `key`; `None` si
/// ya está en el extremo. Las terminales no salen de su proyecto.
pub(crate) fn step(
    key: RowKey,
    down: bool,
    projects: &[ProjectId],
    rows: &[SidebarRow],
) -> Option<Move> {
    match key {
        RowKey::Project(project) => {
            let index = projects.iter().position(|id| *id == project)?;
            let neighbor = if down {
                projects.get(index + 1)?
            } else {
                projects.get(index.checked_sub(1)?)?
            };
            Some(Move::Project {
                project,
                anchor: *neighbor,
                after: down,
            })
        }
        RowKey::Tab(tab) => {
            let project = rows.iter().find_map(|row| match row {
                SidebarRow::Tab { entry, project, .. } if entry.tab == tab => Some(*project),
                _ => None,
            })?;
            let siblings: Vec<TabId> = rows
                .iter()
                .filter_map(|row| match row {
                    SidebarRow::Tab {
                        entry, project: p, ..
                    } if *p == project => Some(entry.tab),
                    _ => None,
                })
                .collect();
            let index = siblings.iter().position(|id| *id == tab)?;
            let neighbor = if down {
                siblings.get(index + 1)?
            } else {
                siblings.get(index.checked_sub(1)?)?
            };
            Some(Move::Tab {
                tab,
                anchor: *neighbor,
                after: down,
            })
        }
    }
}

impl SidebarView {
    /// Las tarjetas solo se reordenan donde el orden es el de la sidebar (en
    /// Agentes manda la urgencia).
    fn cards_draggable(&self) -> bool {
        self.filter != SidebarFilter::Agents
    }

    /// Envuelve una fila para arrastrarla y soltar sobre ella, con su
    /// indicador de inserción.
    pub(super) fn reorderable_row(
        &self,
        row: &SidebarRow,
        element: AnyElement,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let key = row.key();
        let id: ElementId = match key {
            RowKey::Project(project) => ("sidebar-drag-project", project.get()).into(),
            RowKey::Tab(tab) => ("sidebar-drag-tab", tab.get()).into(),
        };
        let marker = self
            .drop_target
            .filter(|target| target.marker.row == key && cx.has_active_drag())
            .map(|target| {
                div()
                    .absolute()
                    .left(metrics.spacing_xs())
                    .right(metrics.spacing_xs())
                    .h(metrics.tab_insert_width())
                    .rounded(metrics.radius_full())
                    .bg(ui.accent)
                    .when(target.marker.after, |this| this.bottom_0())
                    .when(!target.marker.after, |this| this.top_0())
            });
        let wrapper = div()
            .id(id)
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(element)
            .children(marker)
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<ProjectDrag>, _, cx| {
                    let dragged = Dragged::Project(event.drag(cx).project);
                    this.hover_row(dragged, key, event, cx);
                }),
            )
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<CardDrag>, _, cx| {
                    let drag = event.drag(cx);
                    let dragged = Dragged::Tab {
                        tab: drag.tab,
                        project: drag.project,
                    };
                    this.hover_row(dragged, key, event, cx);
                }),
            );
        match row {
            SidebarRow::Project { id, name, host, .. } => {
                let drag = ProjectDrag {
                    project: *id,
                    name: name.clone().into(),
                    icon: if host.is_some() {
                        axf_ui::icons::BRAND_LINUX
                    } else {
                        axf_ui::icons::FOLDER
                    },
                };
                wrapper
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.new(|_| DragGhost::new(drag.name.clone(), drag.icon))
                    })
                    .into_any_element()
            }
            SidebarRow::Tab { entry, project, .. } if self.cards_draggable() => {
                let drag = CardDrag {
                    tab: entry.tab,
                    project: *project,
                    title: entry.title.clone().into(),
                    icon: crate::tab_info::icon(entry),
                };
                wrapper
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.new(|_| DragGhost::new(drag.title.clone(), drag.icon))
                    })
                    .into_any_element()
            }
            SidebarRow::Tab { .. } => wrapper.into_any_element(),
        }
    }

    /// Actualiza el destino si el puntero está sobre la fila `key`.
    fn hover_row<T: 'static>(
        &mut self,
        dragged: Dragged,
        key: RowKey,
        event: &DragMoveEvent<T>,
        cx: &mut Context<'_, Self>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            return;
        }
        let lower = position.y > event.bounds.center().y;
        let target = resolve(dragged, key, lower, &self.rows(cx));
        if self.drop_target != target {
            self.drop_target = target;
            cx.notify();
        }
    }

    /// El puntero salió de la lista: sin destino.
    pub(super) fn leave_list<T: 'static>(
        &mut self,
        event: &DragMoveEvent<T>,
        cx: &mut Context<'_, Self>,
    ) {
        if !event.bounds.contains(&event.event.position) && self.drop_target.take().is_some() {
            cx.notify();
        }
    }

    /// Aplica el destino vigente si corresponde a lo que se suelta.
    pub(super) fn drop_dragged(&mut self, dragged: Dragged, cx: &mut Context<'_, Self>) {
        let Some(target) = self.drop_target.take() else {
            return;
        };
        if target.dragged == dragged {
            self.apply(target.action, cx);
        }
        cx.notify();
    }

    /// Mueve la fila del cursor una posición (Alt+↑/↓).
    pub(super) fn move_cursor_row(&mut self, down: bool, cx: &mut Context<'_, Self>) {
        let Some(key) = self.cursor else {
            return;
        };
        if matches!(key, RowKey::Tab(_)) && !self.cards_draggable() {
            return;
        }
        let rows = self.rows(cx);
        let projects: Vec<ProjectId> = self
            .model
            .read(cx)
            .workspace
            .projects()
            .iter()
            .map(|project| project.id)
            .collect();
        if let Some(action) = step(key, down, &projects, &rows) {
            self.apply(action, cx);
            if let Some(index) = self.rows(cx).iter().position(|row| row.key() == key) {
                self.scroll.scroll_to_item(index);
            }
        }
    }

    fn apply(&mut self, action: Move, cx: &mut Context<'_, Self>) {
        self.model.update(cx, |model, cx| match action {
            Move::Project {
                project,
                anchor,
                after,
            } => model.move_project(project, anchor, after, cx),
            Move::Tab { tab, anchor, after } => model.move_sidebar_tab(tab, anchor, after, cx),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::detail::TabActivity;
    use crate::sidebar::rows::TabEntry;

    fn project(id: u64) -> SidebarRow {
        SidebarRow::Project {
            id: ProjectId::new(id),
            name: format!("p{id}"),
            host: None,
            expanded: true,
            count: 0,
            urgent: None,
        }
    }

    fn tab(project: u64, id: u64) -> SidebarRow {
        SidebarRow::Tab {
            project: ProjectId::new(project),
            entry: TabEntry {
                tab: TabId::new(id),
                title: format!("t{id}"),
                icon: String::new(),
                agent: None,
                activity: TabActivity::Running { idle_for: None },
                profile: None,
                cwd: None,
            },
            active: false,
        }
    }

    /// p1 [t10, t11, t12], p2 [t20], p3 []
    fn rows() -> Vec<SidebarRow> {
        vec![
            project(1),
            tab(1, 10),
            tab(1, 11),
            tab(1, 12),
            project(2),
            tab(2, 20),
            project(3),
        ]
    }

    fn p(id: u64) -> ProjectId {
        ProjectId::new(id)
    }

    fn t(id: u64) -> TabId {
        TabId::new(id)
    }

    fn card(tab: u64, project: u64) -> Dragged {
        Dragged::Tab {
            tab: t(tab),
            project: p(project),
        }
    }

    #[test]
    fn project_goes_before_a_header_or_after_the_whole_block() {
        let rows = rows();
        let before =
            resolve(Dragged::Project(p(3)), RowKey::Project(p(1)), false, &rows).expect("destino");
        assert_eq!(
            before.action,
            Move::Project {
                project: p(3),
                anchor: p(1),
                after: false
            }
        );
        assert_eq!(
            before.marker,
            Marker {
                row: RowKey::Project(p(1)),
                after: false
            }
        );

        let block =
            resolve(Dragged::Project(p(3)), RowKey::Tab(t(11)), false, &rows).expect("destino");
        assert_eq!(
            block.action,
            Move::Project {
                project: p(3),
                anchor: p(1),
                after: true
            }
        );
        assert_eq!(
            block.marker,
            Marker {
                row: RowKey::Tab(t(12)),
                after: true
            }
        );
        assert_eq!(
            resolve(Dragged::Project(p(1)), RowKey::Tab(t(10)), true, &rows),
            None
        );
    }

    #[test]
    fn cards_only_move_within_their_project() {
        let rows = rows();
        let target = resolve(card(12, 1), RowKey::Tab(t(10)), false, &rows).expect("destino");
        assert_eq!(
            target.action,
            Move::Tab {
                tab: t(12),
                anchor: t(10),
                after: false
            }
        );
        assert_eq!(resolve(card(12, 1), RowKey::Tab(t(20)), false, &rows), None);
        assert_eq!(
            resolve(card(12, 1), RowKey::Project(p(2)), false, &rows),
            None
        );
        assert_eq!(resolve(card(12, 1), RowKey::Tab(t(12)), true, &rows), None);

        let header = resolve(card(12, 1), RowKey::Project(p(1)), true, &rows).expect("destino");
        assert_eq!(
            header.action,
            Move::Tab {
                tab: t(12),
                anchor: t(10),
                after: false
            }
        );
        assert_eq!(
            resolve(card(10, 1), RowKey::Project(p(1)), false, &rows),
            None
        );
    }

    #[test]
    fn keyboard_steps_stop_at_the_edges() {
        let rows = rows();
        let projects = [p(1), p(2), p(3)];
        assert_eq!(
            step(RowKey::Project(p(2)), false, &projects, &rows),
            Some(Move::Project {
                project: p(2),
                anchor: p(1),
                after: false
            })
        );
        assert_eq!(step(RowKey::Project(p(3)), true, &projects, &rows), None);
        assert_eq!(
            step(RowKey::Tab(t(11)), true, &projects, &rows),
            Some(Move::Tab {
                tab: t(11),
                anchor: t(12),
                after: true
            })
        );
        assert_eq!(step(RowKey::Tab(t(12)), true, &projects, &rows), None);
        assert_eq!(step(RowKey::Tab(t(20)), false, &projects, &rows), None);
    }
}
