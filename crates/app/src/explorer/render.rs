//! Pintado del explorador: cabecera común, barra de filtro (campo en un pozo
//! y píldora «Cambios»), filas virtualizadas, estados vacíos, pie con la
//! ruta del cursor y menú de teclado.

use axf_ui::components::{Button, ControlSize, EmptyState, Icon, IconSize, Kbd, TextField};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, uniform_list,
};
use axf_ui::{icons, theme};

use super::ExplorerView;
use super::row::RowContext;
use super::tree::DirState;
use crate::actions::{EXPLORER_CONTEXT, RefreshExplorer, RevealInExplorer, explorer as nav};
use crate::right_dock::header::{self, HeaderContext};

impl ExplorerView {
    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let context = HeaderContext::for_project(self.model.read(cx), self.project);
        let this = cx.entity().downgrade();
        let actions = vec![
            header::action(
                "explorer-reveal",
                icons::FOLDER_OPEN,
                "Mostrar la carpeta de la terminal",
                Some("explorer.reveal"),
                |_, window, cx| window.dispatch_action(Box::new(RevealInExplorer), cx),
                cx,
            ),
            header::action(
                "explorer-refresh",
                icons::RESTART,
                "Refrescar",
                Some("explorer.refresh"),
                |_, window, cx| window.dispatch_action(Box::new(RefreshExplorer), cx),
                cx,
            ),
            header::action(
                "explorer-collapse",
                icons::COLLAPSE_ALL,
                "Plegar todo",
                None,
                move |_, window, cx| {
                    this.update(cx, |this, cx| this.collapse_all(window, cx))
                        .ok();
                },
                cx,
            ),
        ];
        header::render(icons::FILE_TREE, "Archivos", context, actions, cx)
    }

    /// ¿Hay un árbol que filtrar? (proyecto local o WSL con la raíz leída).
    fn tree_ready(&self, cx: &Context<'_, Self>) -> bool {
        self.project.is_some()
            && !crate::right_dock::is_ssh(self.model.read(cx), self.project)
            && matches!(self.tree.dir(""), Some(DirState::Ready(_)))
    }

    /// Campo del filtro en un pozo y píldora «Cambios».
    fn render_filter_bar(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let focused = self
            .filter
            .input
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
        let has_text = self
            .filter
            .input
            .as_ref()
            .is_some_and(|input| !input.read(cx).value().is_empty());
        let clear = cx.entity().downgrade();
        let field = div()
            .id("explorer-filter")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .h(metrics.control_height_sm())
            .pl(metrics.spacing_sm())
            .pr(metrics.spacing_xxs())
            .rounded(metrics.radius_md())
            .bg(ui.background.opacity(0.55))
            .border_1()
            .border_color(if focused { ui.accent_muted } else { ui.divider })
            .when(focused, |this| {
                this.shadow(vec![metrics.focus_glow(ui.glow)])
            })
            // Teclas del campo antes que el propio campo: Esc borra (o
            // vuelve al árbol), ↓ y Enter bajan al árbol.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.modifiers.modified() {
                    return;
                }
                match keystroke.key.as_str() {
                    "escape" => {
                        let empty = this
                            .filter
                            .input
                            .as_ref()
                            .is_none_or(|input| input.read(cx).value().is_empty());
                        if empty {
                            this.leave_filter(window, cx);
                        } else {
                            this.clear_filter(window, cx);
                        }
                        cx.stop_propagation();
                    }
                    "down" | "enter" => {
                        this.leave_filter(window, cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }))
            .child(
                Icon::new(icons::SEARCH)
                    .size(IconSize::Sm)
                    .color(if focused { ui.muted } else { ui.subtle }),
            )
            .when_some(self.filter.input.clone(), |this, input| {
                this.child(
                    div().flex_1().min_w_0().child(
                        TextField::new(input)
                            .size(ControlSize::Sm)
                            .borderless()
                            .aria_label("Filtrar archivos")
                            .full_width(),
                    ),
                )
            })
            .when(self.filter.searching, |this| {
                this.child(Icon::new(icons::LOADER).size(IconSize::Xs).color(ui.subtle))
            })
            .when(has_text, |this| {
                this.child(
                    div()
                        .id("explorer-filter-clear")
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .size(metrics.control_icon_xs() * 1.25)
                        .rounded(metrics.radius_full())
                        .cursor_pointer()
                        .hover(|this| this.bg(ui.ghost_hover))
                        .tooltip(axf_ui::components::text_tooltip("Borrar el filtro · Esc"))
                        .on_click(move |_, window, cx| {
                            clear
                                .update(cx, |this, cx| {
                                    this.clear_filter(window, cx);
                                    this.open_filter(None, window, cx);
                                })
                                .ok();
                        })
                        .child(Icon::new(icons::CLOSE).size(IconSize::Xs).color(ui.muted)),
                )
            });

        let changes = self
            .project
            .and_then(|project| self.model.read(cx).git_decorations(project))
            .map(|decorations| decorations.changed_count());
        let pill = changes.map(|count| {
            let on = self.filter.changes_only;
            let toggle = cx.entity().downgrade();
            div()
                .id("explorer-changes")
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_xxs())
                .h(metrics.control_height_sm())
                .px(metrics.spacing_sm())
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(if on { ui.accent_muted } else { ui.divider })
                .when(on, |this| {
                    this.bg(ui.accent_soft).font_weight(FontWeight::SEMIBOLD)
                })
                .when(!on && count == 0, |this| this.opacity(0.5))
                .text_size(metrics.palette_meta_size())
                .text_color(if on { ui.text } else { ui.muted })
                .cursor_pointer()
                .hover(move |this| {
                    this.bg(if on { ui.accent_soft } else { ui.ghost_hover })
                        .text_color(ui.text)
                })
                .tooltip(axf_ui::components::text_tooltip(
                    "Solo los archivos con cambios de git",
                ))
                .on_click(move |_, window, cx| {
                    toggle
                        .update(cx, |this, cx| {
                            this.toggle_changes(cx);
                            this.focus_tree(window, cx);
                        })
                        .ok();
                })
                .child(
                    Icon::new(icons::GIT_BRANCH)
                        .size(IconSize::Xs)
                        .color(if on { ui.accent } else { ui.subtle }),
                )
                .child("Cambios")
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if count > 0 {
                            ui.git_modified
                        } else {
                            ui.subtle
                        })
                        .child(count.to_string()),
                )
        });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_sm())
            .pb(metrics.spacing_sm())
            .child(field)
            .children(pill)
            .into_any_element()
    }

    fn render_body(&mut self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.project.is_none() {
            return EmptyState::new(
                icons::FOLDER,
                "Sin proyecto",
                "Abre una terminal en un proyecto para ver sus archivos.",
            )
            .ring()
            .into_any_element();
        }
        if crate::right_dock::is_ssh(self.model.read(cx), self.project) {
            return crate::right_dock::ssh_unavailable(icons::FOLDER);
        }
        match self.tree.dir("") {
            None | Some(DirState::Loading) => {
                return EmptyState::new(icons::LOADER, "Leyendo archivos…", "")
                    .ring()
                    .into_any_element();
            }
            Some(DirState::Failed(error)) => {
                return EmptyState::new(
                    icons::ALERT_CIRCLE,
                    "No se pudo leer el proyecto",
                    error.clone(),
                )
                .ring()
                .danger()
                .action(
                    Button::new("explorer-retry", "Reintentar")
                        .small()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(RefreshExplorer), cx);
                        }),
                )
                .into_any_element();
            }
            Some(DirState::Ready(entries)) if entries.is_empty() => {
                return EmptyState::new(
                    icons::FOLDER_OPEN,
                    "Carpeta vacía",
                    "Crea archivos desde la terminal; aparecerán aquí solos.",
                )
                .ring()
                .into_any_element();
            }
            Some(DirState::Ready(_)) => {}
        }
        if self.rows.is_empty() && self.narrowing() {
            return self.render_no_matches(cx);
        }
        let metrics = theme::metrics(cx);
        let focused = self.focus.is_focused(window);
        let cursor = self.cursor.as_deref().and_then(|cursor| {
            self.rows
                .iter()
                .find(|row| row.rel == cursor && row.is_entry())
        });
        let context = RowContext {
            decorations: self.project.and_then(|project| {
                let model = self.model.read(cx);
                model
                    .explorer_git_decorations()
                    .then(|| model.git_decorations(project))
                    .flatten()
            }),
            hot: RowContext::hot_dir(cursor),
            query: self.filter.query.clone(),
            focused,
            narrowing: self.narrowing(),
        };
        uniform_list(
            "explorer-rows",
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
        .pb(metrics.spacing_sm())
        .into_any_element()
    }

    /// Filtro o «Cambios» sin nada que mostrar.
    fn render_no_matches(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.filter.searching {
            return EmptyState::new(icons::LOADER, "Buscando…", "")
                .ring()
                .into_any_element();
        }
        if let Some(error) = &self.filter.failed {
            return EmptyState::new(icons::ALERT_CIRCLE, "No se pudo buscar", error.clone())
                .ring()
                .danger()
                .into_any_element();
        }
        let this = cx.entity().downgrade();
        let clear = Button::new("explorer-clear-filter", "Quitar el filtro")
            .small()
            .on_click(move |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.clear_filter(window, cx);
                    this.focus_tree(window, cx);
                })
                .ok();
            });
        let (icon, title, description): (_, SharedString, &str) =
            match (self.filter.query.is_empty(), self.filter.changes_only) {
                (true, _) => (
                    icons::GIT_BRANCH,
                    "Sin cambios".into(),
                    "El árbol de trabajo está limpio.",
                ),
                (false, true) => (
                    icons::SEARCH,
                    format!("Ningún cambio coincide con «{}»", self.filter.query).into(),
                    "Se busca por nombre entre los archivos con cambios.",
                ),
                (false, false) => (
                    icons::SEARCH,
                    format!("Nada coincide con «{}»", self.filter.query).into(),
                    "Se busca por nombre en todo el proyecto, no solo en lo desplegado.",
                ),
            };
        EmptyState::new(icon, title, description)
            .ring()
            .action(clear)
            .into_any_element()
    }

    /// Pie: ruta relativa del cursor y la tecla que importa ahora.
    fn render_footer(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let filter_focused = self
            .filter
            .input
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
        let path = self.cursor.as_ref().map(|rel| {
            let is_dir = self.rows.iter().any(|row| &row.rel == rel && row.is_dir());
            if is_dir {
                format!("{rel}/")
            } else {
                rel.clone()
            }
        });
        let note: Option<SharedString> = if self.filter.truncated && !self.filter.query.is_empty() {
            Some(format!("Primeras {} coincidencias", axf_files::MAX_HITS).into())
        } else {
            None
        };
        let (key, label) = if filter_focused {
            ("Enter", "al árbol")
        } else {
            ("Shift+F10", "menú")
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_sm())
            .min_h(metrics.control_height_sm())
            .px(metrics.spacing_md())
            .pb(metrics.spacing_xs())
            .text_size(metrics.palette_meta_size())
            .text_color(ui.subtle)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .font_family(mono)
                    .children(note.is_none().then_some(path).flatten())
                    .children(note),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(metrics.spacing_xxs())
                    .child(Kbd::new(key))
                    .child(label),
            )
            .into_any_element()
    }
}

impl Render for ExplorerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.ensure_filter_input(window, cx);
        self.rows = self.visible_rows(cx);
        if let Some(index) = self.take_reveal_index() {
            self.scroll_to(index);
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
        let ready = self.tree_ready(cx);
        let header = self.render_header(cx);
        let filter_bar = ready.then(|| self.render_filter_bar(window, cx));
        let body = self.render_body(window, cx);
        let footer = ready.then(|| self.render_footer(window, cx));
        // El contexto de teclado va solo en el árbol: el campo del filtro
        // queda fuera para que `space`, `enter` o `ctrl-c` sean del campo.
        let tree = div()
            .id("explorer")
            .key_context(EXPLORER_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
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
            .on_action(cx.listener(|this, _: &nav::InsertPath, _, cx| this.insert_cursor_path(cx)))
            .on_action(
                cx.listener(|this, _: &nav::CopyPath, _, cx| this.copy_cursor_path(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &nav::CopyRelativePath, _, cx| {
                    this.copy_cursor_path(true, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &nav::Escape, window, cx| this.escape(window, cx)))
            // Escribir con el árbol enfocado empieza a filtrar.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                let modifiers = keystroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
                    return;
                }
                let Some(text) = keystroke.key_char.as_deref() else {
                    return;
                };
                let printable =
                    text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && c != ' ');
                if printable && this.tree_ready(cx) {
                    this.open_filter(Some(text), window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(body);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(filter_bar)
            .child(tree)
            .children(footer)
            .children(keyboard_menu)
    }
}
