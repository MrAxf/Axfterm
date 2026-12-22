//! Selector de ramas de la sección Git: filtro, ramas locales y remotas y
//! «Crear rama» con el texto del filtro. Flota bajo la tarjeta de rama al
//! pulsarla (o con `git.switch_branch` / `git.create_branch`).
//!
//! Qué filas hay y en qué orden es puro ([`entries`]); la vista carga las
//! ramas en segundo plano, filtra y emite la elección.

use axf_git::{BranchRef, GitError, branches};
use axf_ui::components::{ControlSize, Icon, IconSize, SurfaceExt as _, TextField, Tone};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, div,
    transparent_black,
};
use axf_ui::{icons, theme};
use axf_workspace::ProjectId;

use super::parts;
use crate::actions::{GIT_BRANCHES_CONTEXT, palette as nav};
use crate::fuzzy;
use crate::model::{AppModel, BranchChoice};

/// Filas visibles como máximo por sección con un filtro escrito.
const MAX_FILTERED: usize = 50;

/// Sección de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    /// «Crear rama».
    Create,
    /// Ramas locales.
    Local,
    /// Ramas remotas sin rama local del mismo nombre.
    Remote,
}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Create => "Nueva",
            Self::Local => "Locales",
            Self::Remote => "Remotas",
        }
    }
}

/// Una fila del selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) section: Section,
    pub(super) label: String,
    pub(super) detail: Option<String>,
    /// Rama actual: elegirla solo cierra el selector.
    pub(super) current: bool,
    /// El detalle dice por qué no vale (nombre de rama nueva).
    pub(super) invalid: bool,
    /// `None` si no se puede elegir (nombre de rama nueva no válido).
    pub(super) choice: Option<BranchChoice>,
}

/// Ramas que encajan con `query`, de mejor a peor (todas, sin filtro).
fn matching<'a>(items: Vec<&'a BranchRef>, query: &str) -> Vec<&'a BranchRef> {
    if query.is_empty() {
        return items;
    }
    let mut scored: Vec<(i32, usize, &BranchRef)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(i, b)| fuzzy::score(query, &b.name).map(|m| (m.score, i, b)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_FILTERED)
        .map(|(_, _, b)| b)
        .collect()
}

/// Filas para `query`: «Crear rama» si el texto no es ya una rama local,
/// después las locales y las remotas que no tienen rama local con su nombre.
pub(super) fn entries(branches: &[BranchRef], query: &str) -> Vec<Entry> {
    let query = query.trim();
    let mut rows = Vec::new();
    let locals: Vec<&BranchRef> = branches.iter().filter(|b| !b.is_remote()).collect();
    if !query.is_empty() && !locals.iter().any(|b| b.name == query) {
        let reason = branches::invalid_name_reason(query);
        rows.push(Entry {
            section: Section::Create,
            label: format!("Crear rama «{query}»"),
            detail: Some(reason.unwrap_or("desde HEAD").to_owned()),
            current: false,
            invalid: reason.is_some(),
            choice: reason
                .is_none()
                .then(|| BranchChoice::Create(query.to_owned())),
        });
    }
    let mut ordered = locals.clone();
    // Sin filtro, la actual primero.
    ordered.sort_by_key(|b| !b.current);
    for branch in matching(ordered, query) {
        rows.push(Entry {
            section: Section::Local,
            label: branch.name.clone(),
            detail: branch.upstream.clone().map(|up| format!("→ {up}")),
            current: branch.current,
            invalid: false,
            choice: (!branch.current).then(|| BranchChoice::Switch(branch.name.clone())),
        });
    }
    let remotes: Vec<&BranchRef> = branches
        .iter()
        .filter(|b| b.is_remote() && !locals.iter().any(|l| l.name == b.local_name()))
        .collect();
    for branch in matching(remotes, query) {
        rows.push(Entry {
            section: Section::Remote,
            label: branch.name.clone(),
            detail: Some("crear rama local".to_owned()),
            current: false,
            invalid: false,
            choice: Some(BranchChoice::Track(branch.name.clone())),
        });
    }
    rows
}

/// Eventos hacia la sección Git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BranchPickerEvent {
    /// Cerrar sin elegir.
    Dismiss,
    /// Rama elegida.
    Chosen(BranchChoice),
}

/// Selector de ramas.
pub(crate) struct BranchPicker {
    input: Entity<InputState>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    branches: Option<Result<Vec<BranchRef>, GitError>>,
    rows: Vec<Entry>,
    selected: usize,
    _load: Option<Task<()>>,
}

impl std::fmt::Debug for BranchPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BranchPicker")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<BranchPickerEvent> for BranchPicker {}

impl Focusable for BranchPicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BranchPicker {
    /// Abre el selector para `project` y carga sus ramas. `create` cambia el
    /// texto de ayuda para escribir el nombre de una rama nueva.
    pub(crate) fn new(
        model: &Entity<AppModel>,
        project: ProjectId,
        create: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let placeholder = if create {
            "Nombre de la rama nueva"
        } else {
            "Buscar rama o escribir una nueva"
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.refilter(cx),
            InputEvent::PressEnter { .. } => this.accept(cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let task = model.update(cx, |model, cx| model.git_branches(project, cx));
        let load = task.map(|task| {
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| {
                    this.branches = Some(result);
                    this.refilter(cx);
                })
                .ok();
            })
        });
        Self {
            input,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            branches: None,
            rows: Vec::new(),
            selected: 0,
            _load: load,
        }
    }

    /// Enfoca el filtro.
    pub(crate) fn focus_input(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input.update(cx, |state, cx| state.focus(window, cx));
    }

    /// `true` si el foco está en el filtro o en el selector.
    pub(super) fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
            || self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    fn refilter(&mut self, cx: &mut Context<'_, Self>) {
        let query = self.input.read(cx).value().to_string();
        self.rows = match &self.branches {
            Some(Ok(branches)) => entries(branches, &query),
            _ => Vec::new(),
        };
        // La primera fila elegible.
        self.selected = self
            .rows
            .iter()
            .position(|row| row.choice.is_some() || row.current)
            .unwrap_or(0);
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn step(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.rows.is_empty() {
            return;
        }
        let len = self.rows.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn accept(&mut self, cx: &mut Context<'_, Self>) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        match (&row.choice, row.current) {
            (Some(choice), _) => cx.emit(BranchPickerEvent::Chosen(choice.clone())),
            (None, true) => cx.emit(BranchPickerEvent::Dismiss),
            (None, false) => {}
        }
    }

    fn render_row(&self, index: usize, row: &Entry, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let icon = match row.section {
            Section::Create => icons::GIT_BRANCH_PLUS,
            Section::Local => icons::GIT_BRANCH,
            Section::Remote => icons::GIT_SYNC,
        };
        let selected = index == self.selected;
        let line = || {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        div()
            .id(SharedString::from(format!("git-branch-{index}")))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.control_height_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xxs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(if selected {
                ui.accent_muted
            } else {
                transparent_black()
            })
            .map(|this| {
                if selected {
                    this.bg(ui.accent_soft)
                } else {
                    this.hover(|this| this.bg(ui.ghost_hover))
                }
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = index;
                this.accept(cx);
                cx.notify();
            }))
            .child(Icon::new(icon).size(IconSize::Sm).color(if selected {
                ui.accent
            } else {
                ui.muted
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        line()
                            .text_size(metrics.text_md())
                            .text_color(ui.text)
                            .when(row.current, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .child(row.label.clone()),
                    )
                    .when_some(row.detail.clone(), |this, detail| {
                        let text = if row.invalid {
                            // El motivo se lee entero.
                            div().text_color(ui.danger)
                        } else {
                            line().text_color(ui.subtle)
                        };
                        this.child(text.text_size(metrics.palette_meta_size()).child(detail))
                    }),
            )
            .when(row.current, |this| {
                this.child(parts::tag("Actual", None, Tone::Accent, cx).flex_shrink_0())
            })
            .into_any_element()
    }
}

impl Render for BranchPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        // Las cabeceras van dentro del primer elemento de su sección: así
        // cada hijo de la lista es una fila y el scroll sigue a la elegida.
        let rows = self.rows.clone();
        let mut last = None;
        let list: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let heading = (last != Some(row.section)).then(|| row.section.label());
                last = Some(row.section);
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .when_some(heading, |this, heading| {
                        this.child(
                            div()
                                .px(metrics.spacing_sm())
                                .pt(metrics.spacing_sm())
                                .pb(metrics.spacing_xs())
                                .text_size(metrics.palette_meta_size())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui.subtle)
                                .child(heading),
                        )
                    })
                    .child(self.render_row(index, row, cx))
                    .into_any_element()
            })
            .collect();
        let status: Option<SharedString> = match &self.branches {
            None => Some("Cargando ramas…".into()),
            Some(Err(error)) => Some(format!("No se pudieron leer las ramas: {error}").into()),
            Some(Ok(_)) if self.rows.is_empty() => Some("Sin ramas que coincidan".into()),
            Some(Ok(_)) => None,
        };
        let max_height = metrics.palette_list_max_height(window.viewport_size().height, false);
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        div()
            .key_context(GIT_BRANCHES_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Accept, _, cx| this.accept(cx)))
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(BranchPickerEvent::Dismiss)))
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .p(metrics.spacing_sm())
            .overlay_surface(ui, metrics)
            .child(
                parts::well(focused, cx)
                    .h(metrics.control_height_sm())
                    .child(
                        div().flex_1().min_w_0().child(
                            TextField::new(self.input.clone())
                                .size(ControlSize::Sm)
                                .borderless()
                                .prefix_icon(icons::SEARCH)
                                .aria_label("Buscar rama")
                                .full_width(),
                        ),
                    ),
            )
            .child(
                div()
                    .id("git-branch-list")
                    .flex()
                    .flex_col()
                    .gap(metrics.hairline())
                    .max_h(max_height * 0.6)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(list)
                    .when_some(status, |this, status| {
                        this.child(
                            div()
                                .px(metrics.spacing_sm())
                                .py(metrics.spacing_xs())
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.muted)
                                .child(status),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(name: &str, current: bool) -> BranchRef {
        BranchRef {
            name: name.into(),
            remote: None,
            upstream: None,
            current,
        }
    }

    fn remote(name: &str) -> BranchRef {
        BranchRef {
            name: name.into(),
            remote: Some(name.split('/').next().unwrap_or_default().into()),
            upstream: None,
            current: false,
        }
    }

    fn sample() -> Vec<BranchRef> {
        vec![
            local("feat/a", false),
            local("main", true),
            remote("origin/main"),
            remote("origin/fix/b"),
        ]
    }

    #[test]
    fn without_query_current_first_and_tracked_remotes_hidden() {
        let rows = entries(&sample(), "");
        let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["main", "feat/a", "origin/fix/b"]);
        assert!(rows[0].current && rows[0].choice.is_none());
        assert_eq!(
            rows[2].choice,
            Some(BranchChoice::Track("origin/fix/b".into()))
        );
    }

    #[test]
    fn query_offers_create_unless_it_exists() {
        let rows = entries(&sample(), "feat/new");
        assert_eq!(rows[0].section, Section::Create);
        assert_eq!(
            rows[0].choice,
            Some(BranchChoice::Create("feat/new".into()))
        );
        let rows = entries(&sample(), "main");
        assert!(rows.iter().all(|r| r.section != Section::Create));
    }

    #[test]
    fn invalid_new_names_cannot_be_chosen() {
        let rows = entries(&sample(), "a..b");
        assert_eq!(rows[0].section, Section::Create);
        assert_eq!(rows[0].choice, None);
        assert!(rows[0].invalid);
    }
}
