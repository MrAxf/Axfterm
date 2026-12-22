//! Una fila de la lista de cambios: cabecera de grupo, carpeta o archivo.
//! Mismo lenguaje que el explorador (guías de sangría, selección en
//! tarjeta con halo, letra en píldora). Las líneas `+/−` dejan sitio a las
//! acciones al pasar el ratón.

use axf_git::{Badge, Change, FileStatus, Group, StatusKind};
use axf_ui::components::{Icon, IconSize, ProfileIcon, ProfileIconSource, StatusDot, TabStatus};
use axf_ui::gpui::component::menu::ContextMenuExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, StrikethroughStyle, Styled as _, StyledText, div,
};
use axf_ui::{brand, icons, theme};

use super::cursor::row_depth;
use super::rows::Row;
use super::{GitView, RowAction, menu, parts};
use crate::explorer::file_icons;

/// Lo que comparten las filas de un pintado.
pub(super) struct RowContext {
    /// La lista tiene el foco.
    pub(super) focused: bool,
    /// Carpeta (o grupo, con ruta vacía) cuya guía va en acento y el nivel
    /// de esa guía.
    pub(super) hot: Option<(Group, String, u16)>,
}

/// Decoración de `file` en `group`.
fn file_badge(file: &FileStatus, group: Group) -> Badge {
    match group {
        _ if file.kind == StatusKind::Untracked => Badge::Untracked,
        Group::Conflicts => Badge::Conflict,
        Group::Staged | Group::Changes => match file.change_in(group) {
            Change::Deleted => Badge::Deleted,
            Change::Added | Change::Copied => Badge::Added,
            Change::Renamed => Badge::Renamed,
            _ => Badge::Modified,
        },
    }
}

/// Lo que sigue al nombre: qué es si no es un archivo normal, de dónde viene
/// un renombrado o su carpeta (solo en lista: en árbol ya se ve).
fn file_detail(file: &FileStatus, tree: bool) -> Option<String> {
    if file.is_nested_repo() {
        return Some("repositorio anidado".to_owned());
    }
    if file.submodule {
        return Some("submódulo".to_owned());
    }
    match &file.orig_path {
        Some(orig) => Some(format!("← {orig}")),
        None if tree || file.dir().is_empty() => None,
        None => Some(file.dir().to_owned()),
    }
}

/// Icono de un archivo o carpeta en su carril.
fn icon_lane(path: &'static str, dir: bool, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(metrics.icon_lg())
        .mr(metrics.spacing_xs())
        .child(
            ProfileIcon::new(ProfileIconSource::Svg(path))
                .size(IconSize::Md)
                .color(if dir {
                    ui.accent
                } else {
                    brand::icon_color(path, ui.muted)
                }),
        )
        .into_any_element()
}

/// Icono de la ruta de un archivo de git: los repositorios anidados y los
/// submódulos son carpetas.
fn file_icon(file: &FileStatus) -> (&'static str, bool) {
    if file.is_nested_repo() || file.submodule {
        (file_icons::for_dir(false), true)
    } else {
        (file_icons::for_file(file.name()), false)
    }
}

impl GitView {
    /// Carpeta del cursor: la propia si está desplegada; si no, su padre.
    pub(super) fn hot_guide(&self) -> Option<(Group, String, u16)> {
        if !self.tree {
            return None;
        }
        let (index, row) = self.cursor_row()?;
        let owner = match row {
            Row::Group { expanded: true, .. } | Row::Dir { expanded: true, .. } => row,
            _ => self.parent_row(index)?,
        };
        let path = match owner {
            Row::Dir { dir, .. } => self.dir_path(dir)?.to_owned(),
            Row::Group { .. } | Row::File { .. } => String::new(),
        };
        Some((owner.group(), path, row_depth(&owner)))
    }

    /// Ruta de una fila (`""` en los grupos).
    fn row_path(&self, row: Row) -> &str {
        match row {
            Row::Group { .. } => "",
            Row::Dir { dir, .. } => self.dir_path(dir).unwrap_or_default(),
            Row::File { index, .. } => self
                .status
                .as_ref()
                .and_then(|status| status.files.get(index))
                .map_or("", |file| file.path.as_str()),
        }
    }

    /// Guías de sangría: una por nivel en árbol, un margen en lista.
    fn render_guides(&self, row: Row, context: &RowContext, cx: &App) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let depth = row_depth(&row);
        if !self.tree {
            return (depth > 0)
                .then(|| {
                    div()
                        .flex_shrink_0()
                        .w(metrics.list_indent() * 0.7)
                        .into_any_element()
                })
                .into_iter()
                .collect();
        }
        let path = self.row_path(row);
        let hot = context
            .hot
            .as_ref()
            .filter(|(group, dir, _)| {
                *group == row.group()
                    && (dir.is_empty()
                        || path
                            .strip_prefix(dir.as_str())
                            .is_some_and(|rest| rest.starts_with('/')))
            })
            .map(|(_, _, level)| *level);
        (0..depth)
            .map(|level| {
                div()
                    .flex_shrink_0()
                    .h_full()
                    .w(metrics.list_indent())
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h_full()
                            .w(metrics.hairline())
                            .bg(if hot == Some(level) {
                                ui.accent_muted
                            } else {
                                ui.divider
                            }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Carril del chevron (vacío en los archivos del árbol; en lista no hay).
    fn render_chevron(&self, row: Row, cx: &App) -> Option<AnyElement> {
        let expanded = match row {
            Row::Group { expanded, .. } | Row::Dir { expanded, .. } => Some(expanded),
            Row::File { .. } if self.tree => None,
            Row::File { .. } => return None,
        };
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(metrics.list_indent())
                .children(expanded.map(|expanded| {
                    Icon::new(if expanded {
                        icons::CHEVRON_DOWN
                    } else {
                        icons::CHEVRON_RIGHT
                    })
                    .size(IconSize::Xs)
                    .color(ui.subtle)
                }))
                .into_any_element(),
        )
    }

    /// Nombre del archivo en el color de su estado y, atenuado, su detalle:
    /// un único texto que se recorta entero con «…».
    fn render_file_label(&self, file: &FileStatus, badge: Badge, cx: &App) -> StyledText {
        let ui = theme::tokens(cx);
        let color = parts::badge_color(badge, &ui);
        let name = file.name().to_owned();
        let deleted = badge == Badge::Deleted;
        let mut highlights = vec![(
            0..name.len(),
            HighlightStyle {
                color: Some(if deleted { color.opacity(0.7) } else { color }),
                font_weight: Some(FontWeight::MEDIUM),
                strikethrough: deleted.then(|| StrikethroughStyle {
                    thickness: theme::metrics(cx).hairline(),
                    color: Some(ui.subtle),
                }),
                ..HighlightStyle::default()
            },
        )];
        let mut text = name;
        if let Some(detail) = file_detail(file, self.tree) {
            let start = text.len();
            text.push_str("  ");
            text.push_str(&detail);
            highlights.push((
                start..text.len(),
                HighlightStyle {
                    color: Some(ui.subtle),
                    ..HighlightStyle::default()
                },
            ));
        }
        StyledText::new(text).with_highlights(highlights)
    }

    pub(super) fn render_row(
        &self,
        index: usize,
        context: &RowContext,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let (Some(row), Some(status)) = (self.rows.get(index).copied(), self.status.clone()) else {
            return div().into_any_element();
        };
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let key = row.key(&status, &self.dirs);
        let selected = self.cursor.as_deref() == Some(key.as_str());
        let hovered = self.hovered == Some(index);
        let busy = self
            .project
            .is_some_and(|project| self.is_busy(project, &key));
        let text = || {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        // Icono y nombre; a la derecha, contador o líneas y letra.
        let (main, trailing) = match row {
            Row::Group { group, count, .. } => {
                let color = if group == Group::Conflicts {
                    ui.git_conflict
                } else {
                    ui.muted
                };
                let main = vec![
                    text()
                        .text_size(metrics.palette_detail_size())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(group.label())
                        .into_any_element(),
                    parts::count(count, cx)
                        .ml(metrics.spacing_sm())
                        .into_any_element(),
                    div().flex_1().into_any_element(),
                ];
                (main, None)
            }
            Row::Dir {
                dir,
                count,
                expanded,
                ..
            } => {
                let label = self
                    .dirs
                    .get(dir)
                    .map(|dir| dir.label.clone())
                    .unwrap_or_default();
                let main = vec![
                    icon_lane(file_icons::for_dir(expanded), true, cx),
                    text()
                        .flex_1()
                        .text_color(ui.text)
                        .child(label)
                        .into_any_element(),
                ];
                let trailing = parts::count(count, cx)
                    .ml(metrics.spacing_xs())
                    .into_any_element();
                (main, Some(trailing))
            }
            Row::File {
                group,
                index: file_index,
                ..
            } => {
                let Some(file) = status.files.get(file_index) else {
                    return div().into_any_element();
                };
                let badge = file_badge(file, group);
                let (icon, dir) = file_icon(file);
                let mut main = vec![
                    icon_lane(icon, dir, cx),
                    text()
                        .flex_1()
                        .child(self.render_file_label(file, badge, cx))
                        .into_any_element(),
                ];
                if !hovered
                    && let Some(stat) = self
                        .stats
                        .of(group, file)
                        .and_then(|stat| parts::line_stat(stat, cx))
                {
                    main.push(stat.ml(metrics.spacing_sm()).into_any_element());
                }
                let trailing = parts::badge_letter(format!("git-letter-{index}"), badge, cx);
                (main, Some(trailing))
            }
        };
        let trailing = if busy {
            Some(
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_center()
                    .min_w(metrics.icon_md())
                    .ml(metrics.spacing_xs())
                    .child(StatusDot::new(TabStatus::Working))
                    .into_any_element(),
            )
        } else {
            trailing
        };
        let actions = (hovered && !busy).then(|| self.render_row_actions(index, row, &key, cx));
        let click_key = key;
        let list_row = div()
            .id(SharedString::from(format!("git-row-{index}")))
            .flex()
            .items_center()
            .h(metrics.row_height())
            .pr(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .border_color(Hsla::transparent_black())
            .text_size(metrics.text_md())
            .map(|this| match (selected, context.focused) {
                (true, true) => this
                    .bg(ui.ghost_hover)
                    .border_color(ui.accent_muted)
                    .shadow(vec![metrics.focus_glow(ui.glow)]),
                (true, false) => this.bg(ui.ghost_active),
                (false, _) => this.hover(move |this| this.bg(ui.ghost_hover)),
            })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                // La salida de una fila puede llegar tras la entrada en otra.
                let next = if *hovered { Some(index) } else { None };
                if *hovered || this.hovered == Some(index) {
                    this.hovered = next;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.select(click_key.clone(), cx);
                window.focus(&this.focus, cx);
                match row {
                    Row::Group { group, .. } => this.toggle_group(group, cx),
                    Row::Dir { group, dir, .. } => this.toggle_dir(group, dir, cx),
                    Row::File { .. } if event.click_count() == 2 => {
                        this.run(row, RowAction::OpenDiff, window, cx);
                    }
                    Row::File { .. } => {}
                }
            }))
            .children(self.render_guides(row, context, cx))
            .children(self.render_chevron(row, cx))
            .children(main)
            .children(actions)
            .children(trailing);
        let this = cx.entity().downgrade();
        div()
            .id(("git-item", index))
            .child(list_row)
            .context_menu(move |popup, _, _| menu::build(popup, this.clone(), row))
            .into_any_element()
    }

    /// Botones al pasar el ratón: diff, descartar, preparar o quitar y el
    /// menú completo.
    fn render_row_actions(
        &self,
        index: usize,
        row: Row,
        key: &str,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let group = row.group();
        let button = |name: &str,
                      icon: &'static str,
                      tooltip: &'static str,
                      action: RowAction,
                      cx: &mut Context<'_, Self>| {
            parts::small_button(format!("git-{name}-{index}"), icon, tooltip).on_click(cx.listener(
                move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.run(row, action, window, cx);
                },
            ))
        };
        let mut buttons = Vec::with_capacity(4);
        if matches!(row, Row::File { .. }) {
            buttons.push(button(
                "diff",
                icons::FILE_DIFF,
                "Ver diff · Enter",
                RowAction::OpenDiff,
                cx,
            ));
        }
        if RowAction::Discard.applies(group) {
            buttons.push(button(
                "discard",
                icons::UNDO,
                "Descartar… · Supr",
                RowAction::Discard,
                cx,
            ));
        }
        buttons.push(match group {
            Group::Staged => button(
                "unstage",
                icons::WINDOW_MINIMIZE,
                "Quitar del índice · Espacio",
                RowAction::Unstage,
                cx,
            ),
            Group::Conflicts => button(
                "resolve",
                icons::CHECK,
                "Marcar como resuelto · Espacio",
                RowAction::Stage,
                cx,
            ),
            Group::Changes => button(
                "stage",
                icons::PLUS,
                "Preparar · Espacio",
                RowAction::Stage,
                cx,
            ),
        });
        let menu_key = key.to_owned();
        buttons.push(
            parts::small_button(
                format!("git-more-{index}"),
                icons::DOTS,
                "Más acciones · Shift+F10",
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.select(menu_key.clone(), cx);
                this.open_keyboard_menu(window, cx);
            })),
        );
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.hairline())
            .ml(metrics.spacing_xs())
            .children(buttons)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_git::status::parse;

    #[test]
    fn details_say_what_a_row_is() {
        let status = parse(concat!(
            "# branch.oid abc\0# branch.head main\0",
            "1 .M N... 100644 100644 100644 a b src/a.rs\0",
            "1 .M SC.. 160000 160000 160000 a b vendor/lib\0",
            "2 R. N... 100644 100644 100644 a b R100 src/nuevo.rs\0src/viejo.rs\0",
            "? otro/\0",
            "? raiz.txt\0",
        ));
        let details = |tree| -> Vec<Option<String>> {
            status
                .files
                .iter()
                .map(|file| file_detail(file, tree))
                .collect()
        };
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            details(false),
            [
                some("src"),
                some("submódulo"),
                some("← src/viejo.rs"),
                some("repositorio anidado"),
                None
            ]
        );
        assert_eq!(details(true)[0], None);
        assert!(file_icon(&status.files[1]).1);
        assert!(!file_icon(&status.files[0]).1);
    }
}
