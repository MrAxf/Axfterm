//! Pintado de la sección Git: cabecera con la rama (que abre el selector) y
//! la sincronización, asistente o campo de commit, confirmación, filas
//! virtualizadas, estados vacíos y menú de teclado.

use axf_git::{Badge, FileStatus, GitError, Group, LineStat};
use axf_ui::components::{
    Button, ControlSize, EmptyState, Icon, IconButton, IconSize, ListRow, Pill, SectionHeader,
    StatusDot, TabStatus, TextField, Tone,
};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::component::button::{Button as KitButton, ButtonVariants as _};
use axf_ui::gpui::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use axf_ui::gpui::component::{Icon as KitIcon, Sizable as _};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, DragMoveEvent, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, relative,
    uniform_list,
};
use axf_ui::theme::UiTokens;
use axf_ui::{icons, theme};

use super::rows::Row;
use super::sections::{self, Section};
use super::{GitView, RowAction, SectionDrag, menu};
use crate::actions::{
    GIT_CONTEXT, GitCommit, GitCreateBranch, GitFetch, GitPull, GitPush, GitSwitchBranch,
    RefreshGit, git as nav,
};
use crate::model::GitLoad;
use crate::panes::drag::DragGhost;

/// Color de una decoración git (también lo usa el explorador).
pub(crate) fn badge_color(badge: Badge, ui: &UiTokens) -> Hsla {
    match badge {
        Badge::Untracked | Badge::Added => ui.git_added,
        Badge::Modified | Badge::Renamed => ui.git_modified,
        Badge::Deleted => ui.git_deleted,
        Badge::Conflict => ui.git_conflict,
    }
}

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
fn remote_menu() -> impl IntoElement {
    KitButton::new("git-more")
        .icon(KitIcon::default().path(icons::DOTS))
        .ghost()
        .small()
        .tooltip("Ramas y remoto")
        .dropdown_menu(|menu, _, _| {
            let item = |label: &'static str,
                        icon: &'static str,
                        action: Box<dyn axf_ui::gpui::Action>| {
                PopupMenuItem::new(label)
                    .icon(KitIcon::default().path(icon))
                    .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
            };
            menu.item(item(
                "Cambiar de rama…",
                icons::GIT_BRANCH,
                Box::new(GitSwitchBranch),
            ))
            .item(item(
                "Crear rama…",
                icons::GIT_BRANCH_PLUS,
                Box::new(GitCreateBranch),
            ))
            .separator()
            .label("En una pestaña")
            .item(item("Pull", icons::ARROW_BAR_DOWN, Box::new(GitPull)))
            .item(item("Push", icons::ARROW_BAR_UP, Box::new(GitPush)))
            .item(item("Fetch", icons::RESTART, Box::new(GitFetch)))
        })
}

/// Texto `+N −M` de unas líneas.
fn line_stat(stat: LineStat) -> (String, String) {
    (format!("+{}", stat.added), format!("−{}", stat.removed))
}

impl GitView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let ready = self.status.is_some();
        let button = |id: &'static str, icon: &'static str, tooltip: &'static str| {
            IconButton::new(id, icon)
                .size(ControlSize::Sm)
                .icon_size(IconSize::Md)
                .tooltip(tooltip)
        };
        let this = cx.entity().downgrade();
        let open_branches = this.clone();
        let sync = this;
        let syncing = self
            .project
            .is_some_and(|project| self.model.read(cx).git_syncing(project));
        let picker_open = self.branches.is_some();
        let sync_tooltip = match self.status.as_ref().map(|status| &status.branch) {
            _ if syncing => "Sincronizando…".to_owned(),
            Some(branch) if branch.upstream.is_none() => {
                "Publicar la rama (push -u) en segundo plano".to_owned()
            }
            Some(branch) => format!(
                "Sincronizar: fetch, pull ↓{} y push ↑{}",
                branch.behind, branch.ahead
            ),
            None => "Sincronizar".to_owned(),
        };
        let branch = self.status.as_ref().map(|status| {
            let branch = &status.branch;
            div()
                .id("git-branch")
                .flex()
                .mx(metrics.spacing_xs())
                .rounded(metrics.radius_sm())
                .cursor_pointer()
                .hover(|style| style.bg(ui.ghost_hover))
                .when(picker_open, |row| row.bg(ui.ghost_active))
                .on_click(move |_, window, cx| {
                    open_branches
                        .update(cx, |this, cx| this.open_branches(false, window, cx))
                        .ok();
                })
                .items_center()
                .gap(metrics.spacing_xs())
                .min_w_0()
                .px(metrics.spacing_sm())
                .pb(metrics.spacing_xs())
                .text_size(metrics.palette_detail_size())
                .text_color(ui.muted)
                .child(
                    Icon::new(icons::GIT_BRANCH)
                        .size(IconSize::Sm)
                        .color(ui.muted),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(ui.text)
                        .child(branch.display()),
                )
                .child(
                    Icon::new(icons::CHEVRON_DOWN)
                        .size(IconSize::Xs)
                        .color(ui.subtle),
                )
                .when_some(branch.upstream.clone(), |row, upstream| {
                    row.child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(format!("→ {upstream}")),
                    )
                })
                .when(branch.ahead > 0, |row| {
                    row.child(Pill::new(format!("↑{}", branch.ahead), Tone::Accent))
                })
                .when(branch.behind > 0, |row| {
                    row.child(Pill::new(format!("↓{}", branch.behind), Tone::Warning))
                })
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .h(metrics.control_height_sm())
                    .px(metrics.spacing_sm())
                    .mt(metrics.spacing_xs())
                    .mb(metrics.spacing_xxs())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pl(metrics.spacing_xs())
                            .child(SectionHeader::new("Git")),
                    )
                    .when(ready, |header| {
                        header
                            .child(
                                IconButton::new(
                                    "git-sync",
                                    if syncing {
                                        icons::LOADER
                                    } else {
                                        icons::GIT_SYNC
                                    },
                                )
                                .size(ControlSize::Sm)
                                .icon_size(IconSize::Md)
                                .tooltip(sync_tooltip)
                                .on_click(move |_, _, cx| {
                                    if !syncing {
                                        sync.update(cx, |this, cx| this.sync_remote(cx)).ok();
                                    }
                                }),
                            )
                            .child(remote_menu())
                    })
                    .when(ready, |header| {
                        let toggle = cx.entity().downgrade();
                        header.child(
                            button(
                                "git-tree",
                                if self.tree {
                                    icons::MENU
                                } else {
                                    icons::FILE_TREE
                                },
                                if self.tree {
                                    "Ver como lista"
                                } else {
                                    "Ver como árbol"
                                },
                            )
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |this, cx| this.toggle_tree(cx)).ok();
                            }),
                        )
                    })
                    .child(button("git-refresh", icons::RESTART, "Refrescar").on_click(
                        |_, window, cx| window.dispatch_action(Box::new(RefreshGit), cx),
                    )),
            )
            .children(branch)
            .into_any_element()
    }

    /// Asistente de commit o campo libre con botón, según la config.
    fn render_commit(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        self.status.as_ref()?;
        if self.conventional(cx) {
            return Some(self.render_commit_button(cx));
        }
        let input = self.message.clone()?;
        let metrics = theme::metrics(cx);
        let busy = self.busy.contains("commit");
        let staged = self.has_staged();
        Some(
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .px(metrics.spacing_sm())
                .pb(metrics.spacing_xs())
                .child(
                    div().flex_1().min_w_0().child(
                        TextField::new(input)
                            .size(ControlSize::Sm)
                            .aria_label("Mensaje del commit")
                            .full_width(),
                    ),
                )
                .child(
                    Button::new("git-commit", if busy { "…" } else { "Commit" })
                        .icon(icons::GIT_COMMIT)
                        .primary()
                        .small()
                        .disabled(busy || !staged)
                        .tooltip(if staged {
                            "Confirmar lo preparado (Enter en el campo)"
                        } else {
                            "No hay cambios preparados"
                        })
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(GitCommit), cx)),
                )
                .into_any_element(),
        )
    }

    /// Con el asistente: botón que abre el modal y, si hay borrador, su
    /// cabecera.
    fn render_commit_button(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let staged = self.has_staged();
        let busy = self.busy.contains("commit");
        let pending = self
            .wizard
            .as_ref()
            .and_then(|wizard| wizard.read(cx).pending_header(cx));
        let label = if busy {
            "…"
        } else if pending.is_some() {
            "Continuar commit…"
        } else {
            "Commit…"
        };
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xxs())
            .px(metrics.spacing_sm())
            .pb(metrics.spacing_xs())
            .child(
                Button::new("git-commit", label)
                    .icon(icons::GIT_COMMIT)
                    .primary()
                    .small()
                    .full_width()
                    .disabled(busy || !staged)
                    .tooltip(if staged {
                        "Commit guiado (Conventional Commits)"
                    } else {
                        "No hay cambios preparados"
                    })
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(GitCommit), cx)),
            )
            .when_some(pending, |this, header| {
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(header),
                )
            })
            .into_any_element()
    }

    /// Chip del filtro por agente.
    fn render_filter(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let filter = self.filter.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let this = cx.entity().downgrade();
        Some(
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .px(metrics.spacing_sm())
                .pb(metrics.spacing_xs())
                .text_size(metrics.palette_detail_size())
                .text_color(ui.muted)
                .child("Cambios de")
                .child(Pill::new(filter.label.clone(), Tone::Accent).icon(icons::ROBOT))
                .child(div().flex_1())
                .child(
                    Button::new("git-clear-filter", "Ver todo")
                        .ghost()
                        .xsmall()
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.clear_filter(cx)).ok();
                        }),
                )
                .into_any_element(),
        )
    }

    /// Barra de confirmación de un descarte.
    fn render_confirm(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let confirm = self.confirm.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let question = if confirm.tracked.is_empty() {
            format!(
                "¿Borrar {}? No tiene seguimiento: no se puede recuperar.",
                confirm.label
            )
        } else {
            format!(
                "¿Descartar los cambios de {}? No se puede deshacer.",
                confirm.label
            )
        };
        let accept = cx.entity().downgrade();
        let cancel = accept.clone();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_xs())
                .mx(metrics.spacing_sm())
                .mb(metrics.spacing_xs())
                .p(metrics.spacing_sm())
                .rounded(metrics.item_radius())
                .border_1()
                .border_color(Tone::Danger.color(ui).opacity(0.5))
                .bg(ui.danger_soft)
                .child(
                    div()
                        .text_size(metrics.palette_detail_size())
                        .text_color(ui.text)
                        .child(question),
                )
                .child(
                    div()
                        .flex()
                        .gap(metrics.spacing_xs())
                        .child(
                            Button::new("git-confirm", "Descartar")
                                .danger()
                                .small()
                                .on_click(move |_, _, cx| {
                                    accept.update(cx, |this, cx| this.accept_confirm(cx)).ok();
                                }),
                        )
                        .child(
                            Button::new("git-cancel", "Cancelar")
                                .ghost()
                                .small()
                                .on_click(move |_, _, cx| {
                                    cancel.update(cx, |this, cx| this.cancel_confirm(cx)).ok();
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_body(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.project.is_none() {
            return EmptyState::new(
                icons::GIT_BRANCH,
                "Sin proyecto",
                "Abre una terminal en un proyecto para ver sus cambios.",
            )
            .compact()
            .into_any_element();
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return crate::right_dock::ssh_unavailable(icons::GIT_BRANCH);
        }
        if !self.model.read(cx).config.git.enabled {
            return EmptyState::new(
                icons::GIT_BRANCH,
                "Git está desactivado",
                "Actívalo para ver los cambios de este proyecto.",
            )
            .compact()
            .action(
                Button::new("git-enable", "Activar en Ajustes")
                    .icon(icons::SETTINGS)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(crate::actions::settings_section::Git), cx);
                    }),
            )
            .into_any_element();
        }
        match &self.load {
            None | Some(GitLoad::Loading) => {
                return EmptyState::new(icons::LOADER, "Leyendo el repositorio…", "")
                    .compact()
                    .into_any_element();
            }
            Some(GitLoad::Unavailable(GitError::NotARepo)) => {
                return EmptyState::new(
                    icons::GIT_BRANCH,
                    "No es un repositorio git",
                    GitError::NotARepo.detail(),
                )
                .compact()
                .into_any_element();
            }
            Some(GitLoad::Unavailable(error)) => {
                let this = cx.entity().downgrade();
                return EmptyState::new(icons::ALERT_CIRCLE, error_title(error), error.detail())
                    .compact()
                    .action(
                        Button::new("git-retry", "Reintentar")
                            .icon(icons::RESTART)
                            .small()
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| this.refresh(cx)).ok();
                            }),
                    )
                    .into_any_element();
            }
            Some(GitLoad::Ready) => {}
        }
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
                .compact()
                .into_any_element();
        }
        let metrics = theme::metrics(cx);
        uniform_list(
            "git-rows",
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
        .into_any_element()
    }

    fn render_row(&self, index: usize, focused: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let (Some(row), Some(status)) = (self.rows.get(index).copied(), self.status.clone()) else {
            return div().into_any_element();
        };
        let key = row.key(&status, &self.dirs);
        let selected = self.cursor.as_deref() == Some(key.as_str());
        let busy = self.busy.contains(&key);
        let id = SharedString::from(format!("git-row-{index}"));
        let this = cx.entity().downgrade();
        let list_row = match row {
            Row::Group {
                group,
                count,
                expanded,
            } => {
                let toggle = this.clone();
                let click = this.clone();
                let click_key = key.clone();
                ListRow::new(id, group.label())
                    .disclosure(Some(expanded))
                    .disclosure_lane(true)
                    .emphasis(true)
                    .selected(selected)
                    .focused(selected && focused)
                    .trailing(if busy {
                        StatusDot::new(TabStatus::Working).into_any_element()
                    } else {
                        Pill::new(count.to_string(), Tone::Neutral).into_any_element()
                    })
                    .actions(self.render_row_actions(index, row, cx))
                    .on_toggle(move |_, _, cx| {
                        toggle
                            .update(cx, |this, cx| this.toggle_group(group, cx))
                            .ok();
                    })
                    .on_click(move |_, _, cx| {
                        click
                            .update(cx, |this, cx| {
                                this.select(click_key.clone(), cx);
                                this.toggle_group(group, cx);
                            })
                            .ok();
                    })
            }
            Row::Dir {
                group,
                dir,
                depth,
                count,
                expanded,
            } => {
                let label = self
                    .dirs
                    .get(dir)
                    .map(|dir| dir.label.clone())
                    .unwrap_or_default();
                let toggle = this.clone();
                let click = this.clone();
                let click_key = key.clone();
                ListRow::new(id, label)
                    .indent(usize::from(depth))
                    .disclosure(Some(expanded))
                    .disclosure_lane(true)
                    .icon(crate::explorer::file_icons::for_dir(expanded))
                    .selected(selected)
                    .focused(selected && focused)
                    .trailing(if busy {
                        StatusDot::new(TabStatus::Working).into_any_element()
                    } else {
                        Pill::new(count.to_string(), Tone::Neutral).into_any_element()
                    })
                    .actions(self.render_row_actions(index, row, cx))
                    .on_toggle(move |_, _, cx| {
                        toggle
                            .update(cx, |this, cx| this.toggle_dir(group, dir, cx))
                            .ok();
                    })
                    .on_click(move |_, _, cx| {
                        click
                            .update(cx, |this, cx| {
                                this.select(click_key.clone(), cx);
                                this.toggle_dir(group, dir, cx);
                            })
                            .ok();
                    })
            }
            Row::File {
                group,
                index: file_index,
                depth,
            } => {
                let Some(file) = status.files.get(file_index) else {
                    return div().into_any_element();
                };
                let click = this.clone();
                let click_key = key.clone();
                ListRow::new(id, file.name().to_owned())
                    .indent(usize::from(depth))
                    .disclosure_lane(true)
                    .icon(if file.path.ends_with('/') {
                        crate::explorer::file_icons::for_dir(false)
                    } else {
                        crate::explorer::file_icons::for_file(file.name())
                    })
                    .when_some(self.file_detail(file), |row, detail| row.detail(detail))
                    .dimmed(file.worktree == axf_git::Change::Deleted && group == Group::Changes)
                    .selected(selected)
                    .focused(selected && focused)
                    .trailing(self.render_file_trailing(file, group, busy, cx))
                    .actions(self.render_row_actions(index, row, cx))
                    .on_click(move |event: &ClickEvent, window, cx| {
                        click
                            .update(cx, |this, cx| {
                                this.select(click_key.clone(), cx);
                                if event.click_count() == 2 {
                                    this.run(row, RowAction::OpenDiff, window, cx);
                                }
                            })
                            .ok();
                    })
            }
        };
        div()
            .id(("git-item", index))
            .child(list_row)
            .context_menu(move |popup, _, _| menu::build(popup, this.clone(), row))
            .into_any_element()
    }

    /// Carpeta del archivo (solo en lista: en árbol ya la da la carpeta),
    /// o su origen si es un renombrado.
    fn file_detail(&self, file: &FileStatus) -> Option<String> {
        match &file.orig_path {
            Some(orig) => Some(format!("← {orig}")),
            None if self.tree => None,
            None => Some(file.dir().to_owned()),
        }
    }

    /// `+N −M` y la letra del estado.
    fn render_file_trailing(
        &self,
        file: &FileStatus,
        group: Group,
        busy: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let stats = match group {
            Group::Staged => &self.staged_stats,
            _ => &self.worktree_stats,
        };
        let stat = stats.get(&file.path).copied().flatten();
        let badge = match group {
            _ if file.kind == axf_git::StatusKind::Untracked => Badge::Untracked,
            Group::Conflicts => Badge::Conflict,
            Group::Staged | Group::Changes => match file.change_in(group) {
                axf_git::Change::Deleted => Badge::Deleted,
                axf_git::Change::Added | axf_git::Change::Copied => Badge::Added,
                axf_git::Change::Renamed => Badge::Renamed,
                _ => Badge::Modified,
            },
        };
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xs())
            .text_size(metrics.palette_detail_size())
            .when_some(stat, |row, stat| {
                let (added, removed) = line_stat(stat);
                row.when(stat.added > 0, |row| {
                    row.child(div().text_color(ui.git_added).child(added))
                })
                .when(stat.removed > 0, |row| {
                    row.child(div().text_color(ui.git_deleted).child(removed))
                })
            })
            .child(if busy {
                StatusDot::new(TabStatus::Working).into_any_element()
            } else {
                div()
                    .w(metrics.icon_md())
                    .flex()
                    .justify_center()
                    .text_color(badge_color(badge, &ui))
                    .child(badge.letter())
                    .into_any_element()
            })
            .into_any_element()
    }

    /// Botones de hover: diff, preparar/quitar y descartar.
    fn render_row_actions(&self, index: usize, row: Row, cx: &mut Context<'_, Self>) -> AnyElement {
        let group = row.group();
        let this = cx.entity().downgrade();
        let button = |name: &str, icon: &'static str, tooltip: &'static str, action: RowAction| {
            let this = this.clone();
            IconButton::new(SharedString::from(format!("git-{name}-{index}")), icon)
                .size(ControlSize::Xs)
                .icon_size(IconSize::Sm)
                .tooltip(tooltip)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.run(row, action, window, cx))
                        .ok();
                })
        };
        let file = matches!(row, Row::File { .. });
        div()
            .flex()
            .items_center()
            .when(file, |actions| {
                actions.child(button(
                    "diff",
                    icons::FILE_DIFF,
                    "Ver diff",
                    RowAction::OpenDiff,
                ))
            })
            .when(RowAction::Discard.applies(group), |actions| {
                actions.child(button(
                    "discard",
                    icons::UNDO,
                    "Descartar…",
                    RowAction::Discard,
                ))
            })
            .when(RowAction::Stage.applies(group), |actions| {
                actions.child(button("stage", icons::PLUS, "Preparar", RowAction::Stage))
            })
            .when(RowAction::Unstage.applies(group), |actions| {
                actions.child(button(
                    "unstage",
                    icons::WINDOW_MINIMIZE,
                    "Quitar del índice",
                    RowAction::Unstage,
                ))
            })
            .into_any_element()
    }
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.ensure_message(window, cx);
        if std::mem::take(&mut self.clear_message) {
            if let Some(input) = &self.message {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            // Con el asistente, el commit salió del modal: vaciarlo lo cierra.
            if self.conventional(cx)
                && let Some(wizard) = &self.wizard
            {
                wizard.update(cx, |wizard, cx| wizard.finish(window, cx));
            }
        }
        if let Some(wizard) = self.wizard.clone() {
            let (staged, busy) = (self.has_staged(), self.busy.contains("commit"));
            wizard.update(cx, |wizard, cx| wizard.set_state(staged, busy, cx));
        }
        let keyboard_menu = self.menu.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window()
                    .child(menu.view.clone()),
            )
            .with_priority(1)
        });
        let header = self.render_header(cx);
        let branches = self.branches.clone();
        let stack = self.render_sections(cx);
        div()
            .id("git")
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(branches)
            .child(stack)
            .children(keyboard_menu)
    }
}

impl GitView {
    /// Secciones apiladas con sus cabeceras y los divisores entre las
    /// abiertas.
    fn render_sections(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let (collapsed, weights) = {
            let model = self.model.read(cx);
            (
                model.git_collapsed_sections().clone(),
                model.git_section_weights().clone(),
            )
        };
        let open = sections::open_sections(&collapsed);
        let fractions = sections::fractions(&weights, &open);
        let mut children: Vec<AnyElement> = Vec::new();
        for section in sections::SECTIONS {
            let open_index = open.iter().position(|item| *item == section);
            if let Some(index) = open_index.filter(|index| *index > 0) {
                children.push(self.render_divider(index - 1, cx));
            }
            let header = self.render_section_header(section, open_index.is_some(), cx);
            let Some(index) = open_index else {
                children.push(header);
                continue;
            };
            let body = match section {
                Section::Changes => self.render_changes(cx),
                Section::Graph => self.graph.clone().into_any_element(),
            };
            let grow = fractions.get(index).copied().unwrap_or(1.0);
            let bounds = self.section_bounds.clone();
            children.push(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_basis(relative(0.0))
                    .map(|mut this| {
                        this.style().flex_grow = Some(grow);
                        this.style().flex_shrink = Some(1.0);
                        this
                    })
                    .on_prepaint(move |value, _, _| {
                        bounds.borrow_mut().insert(section, value);
                    })
                    .child(header)
                    .child(div().flex().flex_col().flex_1().min_h_0().child(body))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(children)
            .into_any_element()
    }

    /// Cabecera plegable de una sección, con sus botones.
    fn render_section_header(
        &self,
        section: Section,
        open: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let this = cx.entity().downgrade();
        let trailing: Option<AnyElement> = match section {
            Section::Changes => self.status.as_ref().map(|status| {
                Pill::new(status.files.len().to_string(), Tone::Neutral).into_any_element()
            }),
            Section::Graph => Some(self.render_graph_tools(cx)),
        };
        div()
            .id(SharedString::from(format!("git-section-{}", section.id())))
            .group(SharedString::from(format!("git-section-{}", section.id())))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_sm())
            .mx(metrics.spacing_xs())
            .px(metrics.spacing_xs())
            .rounded(metrics.radius_sm())
            .when(section != Section::Changes, |row| {
                row.border_t_1().border_color(ui.divider)
            })
            .cursor_pointer()
            .hover(|row| row.bg(ui.ghost_hover))
            .on_click(move |_, _, cx| {
                this.update(cx, |this, cx| this.toggle_section(section, cx))
                    .ok();
            })
            .child(
                Icon::new(if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                })
                .size(IconSize::Sm)
                .color(ui.muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(SectionHeader::new(section.title())),
            )
            .children(trailing)
            .into_any_element()
    }

    /// Botones de la cabecera del grafo: alcance y refrescar.
    fn render_graph_tools(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let all = self.graph.read(cx).shows_all();
        let scope = self.graph.downgrade();
        let refresh = self.graph.downgrade();
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_xxs())
            // Los clics en los botones no pliegan la sección.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("git-graph-scope", if all { "Todas" } else { "Automático" })
                    .icon(if all { icons::STACK } else { icons::GIT_BRANCH })
                    .ghost()
                    .xsmall()
                    .tooltip(if all {
                        "Todas las ramas; clic para ver solo la actual y su upstream"
                    } else {
                        "Rama actual y su upstream; clic para ver todas las ramas"
                    })
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        scope.update(cx, |graph, cx| graph.toggle_scope(cx)).ok();
                    }),
            )
            .child(
                IconButton::new("git-graph-refresh", icons::RESTART)
                    .size(ControlSize::Xs)
                    .icon_size(IconSize::Sm)
                    .tooltip("Releer el historial")
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        refresh.update(cx, |graph, cx| graph.refresh(cx)).ok();
                    }),
            )
            .into_any_element()
    }

    /// Divisor arrastrable entre la sección abierta `divider` y la
    /// siguiente; doble clic restablece el reparto.
    fn render_divider(&self, divider: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let group = SharedString::from(format!("git-divider-{divider}"));
        let line = div()
            .h(metrics.splitter())
            .w(relative(0.6))
            .rounded(metrics.radius_full())
            .bg(ui.divider)
            .group_hover(group.clone(), |this| this.bg(ui.accent_muted));
        div()
            .id(("git-divider", divider))
            .group(group)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(metrics.splitter_hit())
            .w_full()
            .cursor_row_resize()
            .child(line)
            .on_drag(SectionDrag { divider }, |_, _, _, cx| {
                cx.new(|_| DragGhost::empty())
            })
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SectionDrag>, _, cx| {
                    let drag = *event.drag(cx);
                    this.drag_section(drag.divider, event.event.position.y, cx);
                }),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.reset_sections(cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element()
    }

    /// Sección «Cambios»: commit, filtro, confirmación y lista.
    fn render_changes(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let commit = self.render_commit(cx);
        let filter = self.render_filter(cx);
        let confirm = self.render_confirm(cx);
        let body = self.render_body(cx);
        let gap = theme::metrics(cx).spacing_xxs();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pt(gap)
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
                    .child(body),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_stats_use_true_minus() {
        assert_eq!(
            line_stat(LineStat {
                added: 3,
                removed: 1
            }),
            ("+3".to_owned(), "−1".to_owned())
        );
    }
}
