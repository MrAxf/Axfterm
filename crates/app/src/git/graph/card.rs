//! Tarjeta de un commit al pasar el ratón por el grafo (al estilo GitLens):
//! autor y fecha, refs, mensaje completo, archivos y líneas cambiadas, hash y
//! enlace a la web del remoto.
//!
//! Se pinta como superposición anclada al borde izquierdo del panel, a la
//! altura de la fila y siempre con el mismo ancho. Se puede entrar con el
//! ratón y hacer clic en el hash (lo copia) o en el enlace (abre el
//! navegador). Los detalles se leen en segundo plano al pasar por la fila;
//! la tarjeta observa el grafo y se repinta cuando llegan.

use std::time::Duration;

use axf_git::LineStat;
use axf_git::emoji::emojify;
use axf_ui::components::{Button, Icon, IconSize, SurfaceExt as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Anchor, AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, StatefulInteractiveElement as _,
    Styled as _, Subscription, WeakEntity, Window, anchored, deferred, div, point,
};
use axf_ui::{icons, theme};

use super::rows::{Item, now, relative_time};
use super::{GitGraphView, GraphAction};
use crate::git::parts;

/// Líneas del cuerpo del mensaje que se enseñan como mucho.
const MAX_BODY_LINES: usize = 11;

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
    pub(in crate::git) fn hide_card(&mut self, cx: &mut Context<'_, Self>) {
        self.card_task = None;
        self.card_hovered = false;
        if self.card.take().is_some() {
            cx.notify();
        }
    }

    /// Oculta la tarjeta si su commit ya no está en el historial.
    pub(super) fn hide_orphan_card(&mut self, cx: &mut Context<'_, Self>) {
        let orphan = self.card.as_ref().is_some_and(|card| {
            let id = &card.view.read(cx).id;
            !self.commits.iter().any(|commit| &commit.id == id)
        });
        if orphan {
            self.hide_card(cx);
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

    /// Studio: tarjeta de la primera fila, sin ratón.
    #[cfg(feature = "studio")]
    pub(in crate::git) fn studio_show_card(&mut self, cx: &mut Context<'_, Self>) {
        self.hovered_row = Some(0);
        self.request_details(0, cx);
        self.show_card(0, 0, cx);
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

/// «2 archivos cambiados».
fn files_text(files: u32) -> String {
    if files == 1 {
        "1 archivo cambiado".to_owned()
    } else {
        format!("{files} archivos cambiados")
    }
}

/// Mensaje en asunto y cuerpo; el cuerpo, sin las líneas vacías que lo
/// separan y con un máximo de líneas (`true` si se cortó).
fn split_message(message: &str) -> (String, Vec<String>, bool) {
    let mut lines = message.lines();
    let subject = lines.next().unwrap_or_default().to_owned();
    let body: Vec<&str> = lines.skip_while(|line| line.trim().is_empty()).collect();
    let cut = body.len() > MAX_BODY_LINES;
    let body = body
        .into_iter()
        .take(MAX_BODY_LINES)
        .map(str::to_owned)
        .collect();
    (subject, body, cut)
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
            .gap(metrics.spacing_md())
            .w(metrics.dialog_width() * 0.85)
            .p(metrics.spacing_md())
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
        let mut when = relative_time(now(), commit.time);
        if let Some(details) = details
            && !details.date.is_empty()
        {
            when = format!("{when} · {}", details.date);
        }
        let message = details.map_or(commit.subject.as_str(), |details| details.message.as_str());
        let (subject, body, cut) = split_message(&emojify(message));
        let stat = details.and_then(|details| details.stat);
        let pending = details.is_none() && graph.details_tasks.contains_key(&self.id);
        let avatar = metrics.control_height_md();

        let who = div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(avatar)
                    .rounded(metrics.radius_full())
                    .bg(ui.accent_soft)
                    .child(Icon::new(icons::USER).size(IconSize::Md).color(ui.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(commit.author.clone()),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child(when),
                    ),
            );
        let refs = (!commit.refs.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap(metrics.spacing_xs())
                .children(commit.refs.iter().map(|label| {
                    let (tone, icon) = super::render::ref_style(label.kind);
                    parts::tag(label.name.clone(), Some(icon), tone, cx)
                }))
        });
        let message = div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .whitespace_normal()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(subject))
            .when(!body.is_empty(), |this| {
                this.child(
                    div()
                        .text_color(ui.muted)
                        .children(
                            body.into_iter()
                                .map(|line| div().min_h(metrics.spacing_sm()).child(line)),
                        )
                        .when(cut, |this| this.child("…")),
                )
            });
        let stats = match stat {
            Some(stat) => Some(
                div()
                    .child(files_text(stat.files))
                    .children(parts::line_stat(
                        LineStat {
                            added: stat.insertions,
                            removed: stat.deletions,
                        },
                        cx,
                    )),
            ),
            None if pending => Some(div().child("Leyendo cambios…")),
            None => None,
        }
        .map(|stats| {
            stats
                .flex()
                .items_center()
                .gap(metrics.spacing_md())
                .px(metrics.spacing_md())
                .py(metrics.spacing_sm())
                .rounded(metrics.radius_md())
                .bg(ui.background.opacity(0.55))
                .text_size(metrics.palette_detail_size())
                .text_color(ui.muted)
        });
        let hash = div()
            .font_family(theme::state(cx).fonts.mono.clone())
            .child(
                Button::new("git-card-hash", commit.short().to_owned())
                    .icon(icons::DUPLICATE)
                    .ghost()
                    .small()
                    .tooltip("Copiar hash")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.run(GraphAction::CopyHash, window, cx)
                    })),
            );
        let open = web.map(|label| {
            Button::new("git-card-web", label)
                .icon(icons::EXTERNAL_LINK)
                .ghost()
                .small()
                .on_click(
                    cx.listener(|this, _, window, cx| this.run(GraphAction::OpenWeb, window, cx)),
                )
        });
        card.child(who)
            .children(refs)
            .child(message)
            .children(stats)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(metrics.spacing_xs())
                    .child(hash)
                    .children(open),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_use_singular_and_plural() {
        assert_eq!(files_text(1), "1 archivo cambiado");
        assert_eq!(files_text(2), "2 archivos cambiados");
    }

    #[test]
    fn the_message_splits_into_subject_and_body() {
        let (subject, body, cut) = split_message("feat: algo\n\nUno.\n\nDos.\n");
        assert_eq!(subject, "feat: algo");
        assert_eq!(body, ["Uno.", "", "Dos."]);
        assert!(!cut);
        let long = format!("asunto\n\n{}", "línea\n".repeat(MAX_BODY_LINES + 1));
        let (_, body, cut) = split_message(&long);
        assert_eq!(body.len(), MAX_BODY_LINES);
        assert!(cut);
        assert_eq!(split_message("solo").1, Vec::<String>::new());
    }
}
