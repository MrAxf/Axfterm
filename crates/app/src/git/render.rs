//! Pintado de la sección Git: cabecera común, un único estado vacío cuando
//! no hay repo que enseñar, rama, secciones y lista de cambios.

use axf_git::GitError;
use axf_ui::components::{Button, EmptyState, Icon, IconSize, PopupMenuExt as _, text_tooltip};
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::DropdownMenu as _;
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    relative, uniform_list,
};
use axf_ui::{icons, theme};

use super::row::RowContext;
use super::{GitView, RowAction};
use crate::actions::{self, GIT_CONTEXT, GitToggleTreeView, RefreshGit, git as nav};
use crate::model::GitLoad;
use crate::right_dock::header::{self, HeaderContext};

/// Ancho de las filas de la carga, para que parezcan una lista.
const SKELETON: [f32; 7] = [0.45, 0.70, 0.58, 0.38, 0.64, 0.52, 0.30];

/// Título del estado vacío de un error de git.
fn error_title(error: &GitError) -> &'static str {
    match error {
        GitError::GitMissing(_) => "git no está instalado",
        GitError::NotARepo => "No es un repositorio git",
        GitError::Timeout => "git no responde",
        GitError::Auth(_) => "El remoto pide credenciales",
        GitError::Failed(_) => "No se pudo leer el repositorio",
    }
}

/// Menú «⋯» de la cabecera: ramas y órdenes de red en pestaña.
fn more_menu() -> AnyElement {
    KitButton::new("git-more")
        .icon(KitIcon::default().path(icons::DOTS))
        .ghost()
        .small()
        .tooltip("Ramas y remoto")
        .dropdown_menu(|menu, _, cx| {
            let item = |id: &str, label: &'static str, icon: &'static str| {
                actions::menu_entry(id, cx).label(label).icon(icon)
            };
            menu.entry(item(
                "git.switch_branch",
                "Cambiar de rama…",
                icons::GIT_BRANCH,
            ))
            .entry(item(
                "git.create_branch",
                "Crear rama…",
                icons::GIT_BRANCH_PLUS,
            ))
            .separator()
            .section("En una pestaña")
            .entry(item("git.pull", "Pull", icons::ARROW_BAR_DOWN))
            .entry(item("git.push", "Push", icons::ARROW_BAR_UP))
            .entry(item("git.fetch", "Fetch", icons::RESTART))
        })
        .into_any_element()
}

impl GitView {
    /// Cabecera común; sin repo que enseñar (`ready`), solo refrescar.
    fn render_header(&self, ready: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let context = HeaderContext::for_project(self.model.read(cx), self.project);
        let mut actions = Vec::with_capacity(3);
        if ready {
            let (icon, label) = if self.tree {
                (icons::MENU, "Ver como lista")
            } else {
                (icons::FILE_TREE, "Ver como árbol")
            };
            actions.push(header::action(
                "git-tree",
                icon,
                label,
                Some("git.toggle_tree_view"),
                |_, window, cx| window.dispatch_action(Box::new(GitToggleTreeView), cx),
                cx,
            ));
        }
        actions.push(header::action(
            "git-refresh",
            icons::RESTART,
            "Refrescar",
            Some("git.refresh"),
            |_, window, cx| window.dispatch_action(Box::new(RefreshGit), cx),
            cx,
        ));
        if ready {
            actions.push(more_menu());
        }
        header::render(icons::GIT_BRANCH, "Git", context, actions, cx)
    }

    /// Lo que se enseña en vez del repo: sin proyecto, SSH, desactivado,
    /// leyendo o con error. `None` si hay repo.
    fn render_unavailable(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if self.project.is_none() {
            return Some(
                EmptyState::new(
                    icons::GIT_BRANCH,
                    "Sin proyecto",
                    "Abre una terminal en un proyecto para ver sus cambios.",
                )
                .ring()
                .into_any_element(),
            );
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return Some(crate::right_dock::ssh_unavailable(icons::GIT_BRANCH));
        }
        if !self.model.read(cx).config.git.enabled {
            return Some(
                EmptyState::new(
                    icons::GIT_BRANCH,
                    "Git está desactivado",
                    "Actívalo para ver los cambios de este proyecto.",
                )
                .ring()
                .action(
                    Button::new("git-enable", "Activar en Ajustes")
                        .icon(icons::SETTINGS)
                        .small()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(
                                Box::new(crate::actions::settings_section::Git),
                                cx,
                            );
                        }),
                )
                .into_any_element(),
            );
        }
        match &self.load {
            Some(GitLoad::Ready) if self.status.is_some() => None,
            None | Some(GitLoad::Loading | GitLoad::Ready) => Some(self.render_skeleton(cx)),
            Some(GitLoad::Unavailable(GitError::NotARepo)) => Some(
                EmptyState::new(
                    icons::GIT_BRANCH,
                    error_title(&GitError::NotARepo),
                    "Ejecuta «git init» en la terminal para empezar.",
                )
                .ring()
                .into_any_element(),
            ),
            Some(GitLoad::Unavailable(error)) => Some(
                EmptyState::new(icons::ALERT_CIRCLE, error_title(error), error.detail())
                    .ring()
                    .danger()
                    .action(
                        Button::new("git-retry", "Reintentar")
                            .icon(icons::RESTART)
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    )
                    .into_any_element(),
            ),
        }
    }

    /// Filas grises mientras se lee el repo por primera vez.
    fn render_skeleton(&self, cx: &Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let block = || div().rounded(metrics.radius_sm()).bg(ui.ghost_hover);
        div()
            .id("git-loading")
            .aria_label("Leyendo el repositorio…")
            .flex()
            .flex_col()
            .px(metrics.spacing_sm())
            .children(SKELETON.iter().enumerate().map(|(index, width)| {
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .h(metrics.row_height())
                    .px(metrics.spacing_xs())
                    .when(index % 4 != 0, |this| this.pl(metrics.list_indent()))
                    .child(block().flex_shrink_0().size(metrics.icon_md()))
                    .child(block().h(metrics.icon_xs()).w(relative(*width)))
            }))
            .into_any_element()
    }

    /// Píldora del filtro por agente, con su ✕.
    fn render_filter(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let label = self.path_filter()?.label.clone();
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_sm())
                .px(metrics.spacing_md())
                .pb(metrics.spacing_sm())
                .text_size(metrics.palette_detail_size())
                .text_color(ui.subtle)
                .child("Cambios de")
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .h(metrics.control_height_xs())
                        .pl(metrics.spacing_sm())
                        .pr(metrics.spacing_xxs())
                        .rounded(metrics.radius_full())
                        .bg(ui.accent_soft)
                        .border_1()
                        .border_color(ui.accent_muted)
                        .text_color(ui.text)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Icon::new(icons::ROBOT).size(IconSize::Xs).color(ui.accent))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(label),
                        )
                        .child(
                            div()
                                .id("git-clear-filter")
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .size(metrics.control_icon_xs() * 1.25)
                                .rounded(metrics.radius_full())
                                .cursor_pointer()
                                .hover(|this| this.bg(ui.ghost_active))
                                .tooltip(text_tooltip("Ver todo · Esc"))
                                .on_click(cx.listener(|this, _, _, cx| this.clear_filter(cx)))
                                .child(Icon::new(icons::CLOSE).size(IconSize::Xs).color(ui.muted)),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Filas virtualizadas, o el vacío que toque.
    fn render_list(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.rows.is_empty() {
            let (title, detail) = if self.filter.is_some() {
                (
                    "Sin cambios pendientes del agente",
                    "Lo que tocó ya está confirmado o descartado.",
                )
            } else {
                ("Sin cambios", "El árbol de trabajo está limpio.")
            };
            return EmptyState::new(icons::CIRCLE_CHECK, title, detail)
                .ring()
                .into_any_element();
        }
        let metrics = theme::metrics(cx);
        let context = RowContext {
            focused: self.focus.is_focused(window),
            hot: self.hot_guide(),
        };
        uniform_list(
            "git-rows",
            self.rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| this.render_row(index, &context, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .px(metrics.spacing_sm())
        .pt(metrics.spacing_xxs())
        .pb(metrics.spacing_sm())
        .into_any_element()
    }

    /// Sección «Cambios»: commit, filtro, confirmación y lista.
    pub(super) fn render_changes(
        &mut self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let commit = self.render_commit(window, cx);
        let filter = self.render_filter(cx);
        let confirm = self.render_confirm(cx);
        let list = self.render_list(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(commit)
            .children(filter)
            .children(confirm)
            .child(
                div()
                    .id("git-list")
                    .key_context(GIT_CONTEXT)
                    .track_focus(&self.focus)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_cursor(1, cx)))
                    .on_action(
                        cx.listener(|this, _: &nav::Previous, _, cx| this.move_cursor(-1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &nav::First, _, cx| this.move_cursor(isize::MIN, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &nav::Last, _, cx| this.move_cursor(isize::MAX, cx)),
                    )
                    .on_action(cx.listener(|this, _: &nav::Activate, window, cx| {
                        this.activate_cursor(window, cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &nav::Collapse, _, cx| this.collapse_cursor(cx)),
                    )
                    .on_action(cx.listener(|this, _: &nav::Expand, _, cx| this.expand_cursor(cx)))
                    .on_action(cx.listener(|this, _: &nav::OpenMenu, window, cx| {
                        this.open_keyboard_menu(window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::ToggleStage, window, cx| {
                        this.run_on_cursor(RowAction::ToggleStage, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::Discard, window, cx| {
                        this.run_on_cursor(RowAction::Discard, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::OpenFile, window, cx| {
                        this.run_on_cursor(RowAction::OpenFile, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &nav::Escape, _, cx| this.escape(cx)))
                    .child(list),
            )
            .into_any_element()
    }
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let unavailable = self.render_unavailable(cx);
        let header = self.render_header(unavailable.is_none(), cx);
        let root = div().id("git").flex().flex_col().size_full().child(header);
        if let Some(unavailable) = unavailable {
            return root.child(unavailable);
        }
        self.ensure_draft(window, cx);
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        let branch = self.render_branch_card(cx);
        let stack = self.render_sections(window, cx);
        root.children(branch).child(stack).children(keyboard_menu)
    }
}
