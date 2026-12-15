//! Pintado del grafo: celda de carriles (líneas y nodo) por fila, refs,
//! asunto, autor y fecha; archivos de los commits desplegados y estados
//! vacíos.

use axf_git::emoji::emojify;
use axf_git::graph::{Edge, GraphRow, Half, Lane};
use axf_git::{Badge, Change, Commit, CommitFile, RefKind, RefLabel, WebRemote};
use axf_ui::components::{EmptyState, Icon, IconSize, Pill, Tone};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Pixels, Point, Render,
    StatefulInteractiveElement as _, Styled as _, StyledText, Window, anchored, canvas, deferred,
    div, point, px, transparent_black, uniform_list,
};
use axf_ui::metrics::UiMetrics;
use axf_ui::{icons, theme};

use super::rows::Item;
use super::{GitGraphView, GraphAction, menu};
use crate::actions::{GIT_GRAPH_CONTEXT, git as nav};
use crate::git::badge_color;

/// Refs que se ven en una fila; el resto se resume en «+N».
const MAX_REFS: usize = 2;

/// Lo que pinta la celda del grafo de una fila.
#[derive(Clone, Debug)]
enum Cell {
    /// Fila de un commit: segmentos y nodo.
    Commit {
        row: GraphRow,
        head: bool,
        merge: bool,
    },
    /// Fila intercalada (archivos): carriles que siguen rectos.
    Through(Vec<Lane>),
}

impl Cell {
    /// Carriles que ocupa.
    fn width(&self) -> u16 {
        match self {
            Self::Commit { row, .. } => row.width.max(1),
            Self::Through(lanes) => lanes.iter().map(|lane| lane.lane + 1).max().unwrap_or(1),
        }
    }
}

/// Insignia de un cambio de un commit.
fn change_badge(change: Change) -> Badge {
    match change {
        Change::Added | Change::Copied => Badge::Added,
        Change::Deleted => Badge::Deleted,
        Change::Renamed => Badge::Renamed,
        Change::Unmerged => Badge::Conflict,
        _ => Badge::Modified,
    }
}

/// Tono e icono de una ref.
pub(super) fn ref_style(kind: RefKind) -> (Tone, &'static str) {
    match kind {
        RefKind::Head => (Tone::Accent, icons::GIT_BRANCH),
        RefKind::Branch => (Tone::Neutral, icons::GIT_BRANCH),
        RefKind::Remote => (Tone::Info, icons::GIT_SYNC),
        RefKind::Tag => (Tone::Warning, icons::GIT_COMMIT),
    }
}

/// Pinta la celda en `bounds`.
fn paint_cell(
    cell: &Cell,
    bounds: Bounds<Pixels>,
    metrics: UiMetrics,
    window: &mut Window,
    cx: &App,
) {
    let lane = metrics.graph_lane();
    let stroke = metrics.graph_stroke();
    let x = |index: u16| bounds.left() + lane * (f32::from(index) + 0.5);
    // El lienzo puede ser más bajo que la fila (borde del anillo de foco):
    // las líneas se alargan hasta el borde real de la fila para que se
    // unan con las de las filas vecinas sin huecos.
    let overshoot = ((metrics.row_height() - bounds.size.height) / 2.0).max(px(0.0));
    let top = bounds.top() - overshoot;
    let mid = bounds.top() + bounds.size.height / 2.0;
    let bottom = bounds.bottom() + overshoot;
    let line = |from: (Pixels, Pixels), to: (Pixels, Pixels), color: Hsla, window: &mut Window| {
        let mut path = PathBuilder::stroke(stroke);
        path.move_to(point(from.0, from.1));
        if from.0 == to.0 {
            path.line_to(point(to.0, to.1));
        } else {
            // Curva suave entre carriles (vertical en los dos extremos).
            let bend = (from.1 + to.1) / 2.0;
            path.cubic_bezier_to(point(to.0, to.1), point(from.0, bend), point(to.0, bend));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    let edge = |edge: &Edge, window: &mut Window| {
        let color = theme::graph_lane(cx, edge.color);
        let (y0, y1) = match edge.half {
            Half::Top => (top, mid),
            Half::Bottom => (mid, bottom),
        };
        line((x(edge.from), y0), (x(edge.to), y1), color, window);
    };
    match cell {
        Cell::Through(lanes) => {
            for lane in lanes {
                let color = theme::graph_lane(cx, lane.color);
                line((x(lane.lane), top), (x(lane.lane), bottom), color, window);
            }
        }
        Cell::Commit { row, head, merge } => {
            for item in &row.edges {
                edge(item, window);
            }
            let color = theme::graph_lane(cx, row.color);
            let center = point(x(row.lane), mid);
            let radius = metrics.graph_node();
            let background = theme::tokens(cx).background;
            if *merge {
                // Merge: anillo hueco.
                paint_circle(center, radius, Some(background), window);
                paint_ring(center, radius, stroke, color, window);
            } else {
                paint_circle(center, radius, Some(color), window);
            }
            if *head {
                paint_ring(center, radius + stroke * 2.0, stroke, color, window);
            }
        }
    }
}

/// Círculo relleno.
fn paint_circle(center: Point<Pixels>, radius: Pixels, color: Option<Hsla>, window: &mut Window) {
    let Some(color) = color else {
        return;
    };
    let mut path = PathBuilder::fill();
    path.move_to(point(center.x, center.y - radius));
    let radii = point(radius, radius);
    path.arc_to(
        radii,
        px(0.0),
        false,
        true,
        point(center.x, center.y + radius),
    );
    path.arc_to(
        radii,
        px(0.0),
        false,
        true,
        point(center.x, center.y - radius),
    );
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Circunferencia.
fn paint_ring(
    center: Point<Pixels>,
    radius: Pixels,
    stroke: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(stroke);
    path.move_to(point(center.x, center.y - radius));
    let radii = point(radius, radius);
    path.arc_to(
        radii,
        px(0.0),
        false,
        true,
        point(center.x, center.y + radius),
    );
    path.arc_to(
        radii,
        px(0.0),
        false,
        true,
        point(center.x, center.y - radius),
    );
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl GitGraphView {
    /// Celda del grafo de la fila `index`.
    fn cell(&self, row: Item) -> Option<Cell> {
        match row {
            Item::Commit(index) => {
                let commit = self.commits.get(index)?;
                Some(Cell::Commit {
                    row: self.layout.get(index)?.clone(),
                    head: commit.is_head(),
                    merge: commit.parents.len() > 1,
                })
            }
            Item::File { commit, .. } | Item::Loading(commit) => {
                Some(Cell::Through(self.layout.get(commit)?.below.clone()))
            }
            Item::LoadMore => None,
        }
    }

    fn render_cell(&self, cell: Cell, cx: &App) -> AnyElement {
        let metrics = theme::metrics(cx);
        let width = metrics.graph_lane() * f32::from(cell.width());
        div()
            .flex_shrink_0()
            .w(width)
            .h_full()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| paint_cell(&cell, bounds, metrics, window, cx),
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn render_refs(refs: &[RefLabel], cx: &App) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let mut pills: Vec<AnyElement> = refs
            .iter()
            .take(MAX_REFS)
            .map(|label| {
                let (tone, icon) = ref_style(label.kind);
                // Una rama de nombre largo cede antes que el asunto.
                div()
                    .flex()
                    .flex_shrink(1.0)
                    .min_w_0()
                    .max_w(metrics.graph_lane() * 9.0)
                    .child(Pill::new(label.name.clone(), tone).icon(icon))
                    .into_any_element()
            })
            .collect();
        if refs.len() > MAX_REFS {
            pills.push(
                Pill::new(format!("+{}", refs.len() - MAX_REFS), Tone::Neutral).into_any_element(),
            );
        }
        pills
    }

    /// Refs y, en un único texto que se recorta entero con «…», el asunto
    /// seguido del autor (atenuado).
    fn render_commit_content(&self, commit: &Commit, cx: &App) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let subject = emojify(&commit.subject).into_owned();
        let text = format!("{subject}  {}", commit.author);
        let author = subject.len()..text.len();
        let mut highlights = vec![(
            author,
            HighlightStyle {
                color: Some(ui.subtle),
                ..HighlightStyle::default()
            },
        )];
        if commit.is_head() {
            highlights.push((
                0..subject.len(),
                HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                },
            ));
        }
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .children(Self::render_refs(&commit.refs, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(ui.text)
                    .child(StyledText::new(text).with_highlights(highlights)),
            )
            .into_any_element()
    }

    fn render_file_content(&self, file: &CommitFile, cx: &App) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let badge = change_badge(file.change);
        let detail = match &file.orig_path {
            Some(orig) => format!("← {orig}"),
            None => file.dir().to_owned(),
        };
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(
                div().flex_shrink_0().child(
                    Icon::new(crate::explorer::file_icons::for_file(file.name()))
                        .size(IconSize::Md)
                        .color(ui.muted),
                ),
            )
            .child(
                div()
                    .flex_shrink(1.0)
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(if file.change == Change::Deleted {
                        ui.muted
                    } else {
                        ui.text
                    })
                    .child(file.name().to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.subtle)
                    .child(detail),
            )
            .child(
                div()
                    .w(metrics.icon_md())
                    .flex()
                    .flex_shrink_0()
                    .justify_center()
                    .text_size(metrics.palette_detail_size())
                    .text_color(badge_color(badge, &ui))
                    .child(badge.letter()),
            )
            .into_any_element()
    }

    fn render_row(&self, index: usize, focused: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).copied() else {
            return div().into_any_element();
        };
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let key = row.key(&self.commits);
        let selected = self.cursor.as_deref() == Some(key.as_str());
        let content = match row {
            Item::Commit(commit) => match self.commits.get(commit) {
                Some(commit) => self.render_commit_content(commit, cx),
                None => div().into_any_element(),
            },
            Item::File { commit, file } => match self
                .commits
                .get(commit)
                .and_then(|commit| self.files.get(&commit.id))
                .and_then(|files| files.get(file))
            {
                Some(file) => self.render_file_content(file, cx),
                None => div().into_any_element(),
            },
            Item::Loading(_) => div()
                .text_size(metrics.palette_detail_size())
                .text_color(ui.subtle)
                .child("Leyendo archivos…")
                .into_any_element(),
            Item::LoadMore => div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .pl(metrics.spacing_xs())
                .text_size(metrics.palette_detail_size())
                .text_color(ui.muted)
                .child(
                    Icon::new(if self.loading {
                        icons::LOADER
                    } else {
                        icons::CHEVRON_DOWN
                    })
                    .size(IconSize::Sm)
                    .color(ui.muted),
                )
                .child(if self.loading {
                    "Cargando…"
                } else {
                    "Cargar más historial"
                })
                .into_any_element(),
        };
        let cell = self.cell(row).map(|cell| self.render_cell(cell, cx));
        let indent = matches!(row, Item::File { .. } | Item::Loading(_));
        let this = cx.entity().downgrade();
        let click = this.clone();
        let click_key = key.clone();
        let hover = this.clone();
        let web = self.web.as_ref().map(WebRemote::label);
        div()
            .id(("git-graph-row", index))
            .relative()
            // Todo el ancho de la lista: el resaltado ocupa la fila entera y
            // los textos se recortan con «…» en vez de desbordar.
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.row_height())
            .pl(metrics.spacing_xs())
            .pr(metrics.spacing_sm())
            .rounded(metrics.item_radius())
            .border_1()
            .border_color(if selected && focused {
                ui.focus
            } else {
                transparent_black()
            })
            .text_size(metrics.text_md())
            .cursor_pointer()
            .when(selected, |this| this.bg(ui.accent_soft))
            .when(!selected, |this| {
                this.hover(move |this| this.bg(ui.sidebar_hover))
                    .active(move |this| this.bg(ui.sidebar_active))
            })
            .children(cell)
            .when(indent, |this| {
                this.child(div().flex_shrink_0().w(metrics.spacing_xs()))
            })
            .child(content)
            // Tarjeta del commit a la izquierda del panel al pasar el ratón.
            .when(matches!(row, Item::Commit(_)), |this| {
                this.on_hover(move |hovered, _, cx| {
                    if let Item::Commit(commit) = row {
                        hover
                            .update(cx, |this, cx| this.hover_row(index, commit, *hovered, cx))
                            .ok();
                    }
                })
            })
            .on_click(move |event: &ClickEvent, window, cx| {
                click
                    .update(cx, |this, cx| {
                        this.select(click_key.clone(), cx);
                        match row {
                            Item::Commit(index) => this.toggle_commit(index, cx),
                            Item::File { .. } if event.click_count() == 2 => {
                                this.run(row, GraphAction::OpenDiff, window, cx);
                            }
                            Item::LoadMore => this.load_more(cx),
                            _ => {}
                        }
                    })
                    .ok();
            })
            .context_menu(move |popup, _, _| menu::build(popup, this.clone(), row, web))
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return crate::right_dock::ssh_unavailable(icons::GIT_COMMIT);
        }
        if self.rows.is_empty() {
            let (icon, title, detail) = match (&self.error, self.loading, self.project) {
                (_, _, None) => (icons::GIT_COMMIT, "Sin proyecto", String::new()),
                (_, true, _) => (icons::LOADER, "Leyendo el historial…", String::new()),
                (Some(error), _, _) => (
                    icons::ALERT_CIRCLE,
                    "No se pudo leer el historial",
                    error.detail(),
                ),
                (None, false, _) => (
                    icons::GIT_COMMIT,
                    "Sin commits",
                    "Aún no hay historial en esta rama.".to_owned(),
                ),
            };
            return EmptyState::new(icon, title, detail)
                .compact()
                .into_any_element();
        }
        let metrics = theme::metrics(cx);
        uniform_list(
            "git-graph-rows",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                let focused = this.focus.is_focused(window);
                range
                    .map(|index| this.render_row(index, focused, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .px(metrics.spacing_xs())
        .pb(metrics.spacing_sm())
        // Al desplazar, la tarjeta ya no apunta a su fila.
        .on_scroll(cx.listener(|this, _, _, cx| this.hide_card(cx)))
        .into_any_element()
    }
}

impl Render for GitGraphView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        let card = self.render_card(cx);
        let body = self.render_body(cx);
        div()
            .id("git-graph")
            .key_context(GIT_GRAPH_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::First, _, cx| this.move_cursor(isize::MIN, cx)))
            .on_action(cx.listener(|this, _: &nav::Last, _, cx| this.move_cursor(isize::MAX, cx)))
            .on_action(
                cx.listener(|this, _: &nav::Activate, window, cx| this.activate_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::Collapse, _, cx| this.collapse_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::Expand, _, cx| this.expand_cursor(cx)))
            .on_action(cx.listener(|this, _: &nav::OpenMenu, window, cx| {
                this.open_keyboard_menu(window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::OpenFile, window, cx| {
                this.run_on_cursor(GraphAction::OpenFile, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Escape, _, cx| this.escape(cx)))
            .child(body)
            .children(card)
            .children(keyboard_menu)
    }
}
