//! Tarjeta de un commit al pasar el ratón por el grafo (al estilo GitLens):
//! autor y fecha, refs, mensaje completo, archivos y líneas cambiadas, hash y
//! enlace a la web del remoto.
//!
//! Se pinta como superposición anclada al borde izquierdo del panel, a la
//! altura de la fila y siempre con el mismo ancho. Se puede entrar con el
//! ratón y hacer clic en el hash (lo copia) o en el enlace (abre el
//! navegador). Los detalles se leen en segundo plano al pasar por la fila;
//! la tarjeta observa el grafo y se repinta cuando llegan.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axf_git::ShortStat;
use axf_git::emoji::emojify;
use axf_ui::components::{Icon, IconSize, Pill, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, anchored,
    deferred, div, point,
};
use axf_ui::{icons, theme};

use super::rows::{Item, relative_time};
use super::{GitGraphView, GraphAction};

/// Líneas del mensaje que se enseñan como mucho.
const MAX_MESSAGE_LINES: usize = 12;

/// Espera antes de mostrar la tarjeta (no parpadea al recorrer la lista).
const SHOW_DELAY: Duration = Duration::from_millis(350);

/// Espera antes de ocultarla (da tiempo a entrar en ella con el ratón).
const HIDE_DELAY: Duration = Duration::from_millis(200);

/// Tarjeta visible y dónde se ancla (esquina superior derecha).
pub(super) struct HoverCard {
    view: Entity<CommitCard>,
    position: Point<Pixels>,
}

impl GitGraphView {
    /// El ratón entra o sale de la fila `row` (commit `commit`).
    pub(super) fn hover_row(
        &mut self,
        row: usize,
        commit: usize,
        hovered: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if !hovered {
            // Los eventos de dos filas pueden llegar en cualquier orden: solo
            // cuenta la salida de la fila que sigue bajo el ratón.
            if self.hovered_row == Some(row) {
                self.hovered_row = None;
                self.schedule_hide(cx);
            }
            return;
        }
        self.hovered_row = Some(row);
        self.request_details(commit, cx);
        if self.card.is_some() {
            // Ya hay una a la vista: se cambia sin esperar.
            self.card_task = None;
            self.show_card(row, commit, cx);
            return;
        }
        self.card_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOW_DELAY).await;
            this.update(cx, |this, cx| this.show_card(row, commit, cx))
                .ok();
        }));
    }

    /// El ratón entra o sale de la tarjeta.
    fn hover_card(&mut self, hovered: bool, cx: &mut Context<'_, Self>) {
        self.card_hovered = hovered;
        if hovered {
            self.card_task = None;
        } else {
            self.schedule_hide(cx);
        }
    }

    /// Oculta la tarjeta tras [`HIDE_DELAY`] si el ratón no entra en ella.
    fn schedule_hide(&mut self, cx: &mut Context<'_, Self>) {
        self.card_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIDE_DELAY).await;
            this.update(cx, |this, cx| {
                if !this.card_hovered && this.hovered_row.is_none() {
                    this.hide_card(cx);
                }
            })
            .ok();
        }));
    }

    /// Oculta la tarjeta ya.
    pub(super) fn hide_card(&mut self, cx: &mut Context<'_, Self>) {
        self.card_task = None;
        self.card_hovered = false;
        if self.card.take().is_some() {
            cx.notify();
        }
    }

    /// Muestra la tarjeta de `commit` junto a la fila `row`, pegada al borde
    /// izquierdo de la lista.
    fn show_card(&mut self, row: usize, commit: usize, cx: &mut Context<'_, Self>) {
        let Some(id) = self.commits.get(commit).map(|commit| commit.id.clone()) else {
            return;
        };
        let metrics = theme::metrics(cx);
        let position = {
            let state = self.scroll.0.borrow();
            let bounds = state.base_handle.bounds();
            let offset = state.base_handle.offset();
            let top = bounds.origin.y + offset.y + metrics.row_height() * row as f32;
            let top = top.clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
            point(bounds.origin.x - metrics.spacing_sm(), top)
        };
        let same = self
            .card
            .as_ref()
            .is_some_and(|card| card.view.read(cx).id == id);
        if same {
            if let Some(card) = &mut self.card {
                card.position = position;
            }
        } else {
            let graph = cx.entity();
            let view = cx.new(|cx| CommitCard::new(&graph, id, cx));
            self.card = Some(HoverCard { view, position });
        }
        cx.notify();
    }

    /// Superposición con la tarjeta, si hay una.
    pub(super) fn render_card(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let card = self.card.as_ref()?;
        let metrics = theme::metrics(cx);
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .position(card.position)
                    .snap_to_window_with_margin(metrics.spacing_sm())
                    .child(card.view.clone()),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// Tarjeta de un commit.
pub(crate) struct CommitCard {
    graph: WeakEntity<GitGraphView>,
    id: String,
    _observe: Subscription,
}

impl std::fmt::Debug for CommitCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitCard")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl CommitCard {
    pub(crate) fn new(
        graph: &Entity<GitGraphView>,
        id: String,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        Self {
            graph: graph.downgrade(),
            id,
            _observe: cx.observe(graph, |_, _, cx| cx.notify()),
        }
    }

    /// Ejecuta `action` sobre el commit de la tarjeta.
    fn run(&self, action: GraphAction, window: &mut Window, cx: &mut Context<'_, Self>) {
        let id = self.id.clone();
        self.graph
            .update(cx, |graph, cx| {
                if let Some(index) = graph.commits.iter().position(|commit| commit.id == id) {
                    graph.run(Item::Commit(index), action, window, cx);
                }
            })
            .ok();
    }
}

/// «2 archivos cambiados», «4 inserciones(+)», «1 eliminación(-)»; las
/// partes a cero se omiten (salvo los archivos).
fn stat_parts(stat: ShortStat) -> (String, Option<String>, Option<String>) {
    let files = if stat.files == 1 {
        "1 archivo cambiado".to_owned()
    } else {
        format!("{} archivos cambiados", stat.files)
    };
    let insertions = (stat.insertions > 0).then(|| {
        if stat.insertions == 1 {
            "1 inserción(+)".to_owned()
        } else {
            format!("{} inserciones(+)", stat.insertions)
        }
    });
    let deletions = (stat.deletions > 0).then(|| {
        if stat.deletions == 1 {
            "1 eliminación(-)".to_owned()
        } else {
            format!("{} eliminaciones(-)", stat.deletions)
        }
    });
    (files, insertions, deletions)
}

/// Segundos Unix de ahora.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

impl Render for CommitCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let graph = self.graph.clone();
        // Ancho fijo: todas las tarjetas miden lo mismo.
        let card = div()
            .id("git-commit-card")
            .occlude()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .w(metrics.dialog_width() * 0.85)
            .p(metrics.spacing_sm())
            .overlay_surface(ui, metrics)
            .text_size(metrics.text_sm())
            .text_color(ui.text)
            .on_hover(move |hovered, _, cx| {
                graph
                    .update(cx, |graph, cx| graph.hover_card(*hovered, cx))
                    .ok();
            });
        let Some(graph) = self.graph.upgrade() else {
            return card;
        };
        let graph = graph.read(cx);
        let Some(commit) = graph.commits.iter().find(|commit| commit.id == self.id) else {
            return card;
        };
        let details = graph.details.get(&self.id);
        let web = graph.web.as_ref().map(|web| web.label());
        let when = match details {
            Some(details) if !details.date.is_empty() => {
                format!("{} ({})", relative_time(now(), commit.time), details.date)
            }
            _ => relative_time(now(), commit.time),
        };
        let message =
            details.map_or_else(|| commit.subject.clone(), |details| details.message.clone());
        let message = emojify(&message).into_owned();
        let total_lines = message.lines().count();
        let lines: Vec<String> = message
            .lines()
            .take(MAX_MESSAGE_LINES)
            .map(str::to_owned)
            .collect();
        let stat = details.and_then(|details| details.stat);
        let pending = details.is_none();

        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(metrics.spacing_xs())
            .child(Icon::new(icons::USER).size(IconSize::Sm).color(ui.accent))
            .child(
                div()
                    .text_color(ui.accent)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(commit.author.clone()),
            )
            .child(div().text_color(ui.subtle).child("·"))
            .child(div().text_color(ui.muted).child(when));
        let refs = (!commit.refs.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap(metrics.spacing_xxs())
                .children(commit.refs.iter().map(|label| {
                    let (tone, icon) = super::render::ref_style(label.kind);
                    Pill::new(label.name.clone(), tone).icon(icon)
                }))
        });
        let body = div()
            .flex()
            .flex_col()
            .whitespace_normal()
            .children(lines.into_iter().enumerate().map(|(index, line)| {
                div()
                    .min_h(metrics.spacing_sm())
                    .when(index == 0, |this| this.font_weight(FontWeight::MEDIUM))
                    .child(line)
            }))
            .when(total_lines > MAX_MESSAGE_LINES, |this| {
                this.child(div().text_color(ui.subtle).child("…"))
            });
        let stats = match stat {
            Some(stat) => {
                let (files, insertions, deletions) = stat_parts(stat);
                Some(
                    div()
                        .flex()
                        .flex_wrap()
                        .text_color(ui.muted)
                        .child(files)
                        .when_some(insertions, |this, text| {
                            this.child(", ")
                                .child(div().text_color(ui.git_added).child(text))
                        })
                        .when_some(deletions, |this, text| {
                            this.child(", ")
                                .child(div().text_color(ui.git_deleted).child(text))
                        }),
                )
            }
            None if pending => Some(div().text_color(ui.subtle).child("Leyendo cambios…")),
            None => None,
        };
        let copy = cx.listener(|this, _, window, cx| this.run(GraphAction::CopyHash, window, cx));
        let open = cx.listener(|this, _, window, cx| this.run(GraphAction::OpenWeb, window, cx));
        let link = |id: &'static str, icon: &'static str, label: SharedString| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(metrics.spacing_xxs())
                .px(metrics.spacing_xxs())
                .rounded(metrics.radius_sm())
                .cursor_pointer()
                .text_color(ui.accent)
                .hover(|this| this.bg(ui.ghost_hover))
                .child(Icon::new(icon).size(IconSize::Sm).color(ui.accent))
                .child(label)
        };
        let footer = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(metrics.spacing_xs())
            .pt(metrics.spacing_xs())
            .border_t_1()
            .border_color(ui.divider)
            .child(
                link(
                    "git-card-hash",
                    icons::GIT_COMMIT,
                    SharedString::from(commit.short().to_owned()),
                )
                .tooltip(axf_ui::components::text_tooltip("Copiar hash"))
                .on_click(copy),
            )
            .when_some(web, |this, label| {
                this.child(div().text_color(ui.divider).child("|")).child(
                    link(
                        "git-card-web",
                        icons::EXTERNAL_LINK,
                        SharedString::from(label),
                    )
                    .on_click(open),
                )
            });
        card.child(header)
            .children(refs)
            .child(body)
            .children(stats)
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_text_uses_singular_and_plural() {
        let one = stat_parts(ShortStat {
            files: 1,
            insertions: 1,
            deletions: 1,
        });
        assert_eq!(
            one,
            (
                "1 archivo cambiado".to_owned(),
                Some("1 inserción(+)".to_owned()),
                Some("1 eliminación(-)".to_owned())
            )
        );
        let many = stat_parts(ShortStat {
            files: 2,
            insertions: 4,
            deletions: 0,
        });
        assert_eq!(many.0, "2 archivos cambiados");
        assert_eq!(many.1.as_deref(), Some("4 inserciones(+)"));
        assert_eq!(many.2, None);
    }
}
