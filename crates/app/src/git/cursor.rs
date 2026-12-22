//! Cursor de la lista de cambios: moverlo, plegar y desplegar con él,
//! Enter y Esc, y dónde queda cuando su fila desaparece.

use axf_git::Group;
use axf_ui::gpui::{Context, ScrollStrategy, Window};

use super::rows::{self, Row};
use super::{GitEvent, GitView, RowAction};

/// Sangría de una fila (0 en los grupos).
pub(super) fn row_depth(row: &Row) -> u16 {
    match row {
        Row::Group { .. } => 0,
        Row::Dir { depth, .. } | Row::File { depth, .. } => *depth,
    }
}

/// Fila a la que pasa el cursor cuando la suya (en `index`) ya no está: la
/// que ocupa su sitio o, si es la cabecera de otro grupo, el archivo de
/// encima. Así se preparan varios archivos seguidos con Espacio.
fn fallback(rows: &[Row], index: usize) -> Option<usize> {
    let next = index.min(rows.len().checked_sub(1)?);
    let above = next.checked_sub(1);
    match (rows.get(next), above) {
        (Some(Row::Group { .. }), Some(above)) if matches!(rows[above], Row::File { .. }) => {
            Some(above)
        }
        _ => Some(next),
    }
}

impl GitView {
    /// Clave de una fila.
    pub(super) fn row_key(&self, row: &Row) -> Option<String> {
        Some(row.key(self.status.as_ref()?, &self.dirs))
    }

    pub(super) fn first_file_key(&self) -> Option<String> {
        let row = self
            .rows
            .iter()
            .find(|row| matches!(row, Row::File { .. }))
            .or_else(|| self.rows.first())?;
        self.row_key(row)
    }

    pub(super) fn cursor_row(&self) -> Option<(usize, Row)> {
        let cursor = self.cursor.as_deref()?;
        let status = self.status.as_ref()?;
        self.rows
            .iter()
            .position(|row| row.key(status, &self.dirs) == cursor)
            .map(|index| (index, self.rows[index]))
    }

    /// Tras rehacer las filas: el cursor sigue a la suya o pasa a otra.
    pub(super) fn settle_cursor(&mut self) {
        if self.cursor.is_none() {
            return;
        }
        if let Some((index, _)) = self.cursor_row() {
            self.cursor_index = index;
            return;
        }
        let next = fallback(&self.rows, self.cursor_index);
        self.cursor = next.and_then(|index| self.row_key(&self.rows[index]));
        self.cursor_index = next.unwrap_or(0);
    }

    /// Fila padre de `index` (carpeta o grupo): la anterior con menos
    /// sangría.
    pub(super) fn parent_row(&self, index: usize) -> Option<Row> {
        let depth = row_depth(self.rows.get(index)?);
        self.rows[..index]
            .iter()
            .rev()
            .find(|row| row_depth(row) < depth)
            .copied()
    }

    pub(super) fn select(&mut self, key: String, cx: &mut Context<'_, Self>) {
        self.cursor = Some(key);
        if let Some((index, _)) = self.cursor_row() {
            self.cursor_index = index;
        }
        cx.notify();
    }

    pub(super) fn move_cursor(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let current = self.cursor_row().map(|(index, _)| index);
        let next = match (current, delta) {
            (_, isize::MIN) => 0,
            (_, isize::MAX) => last,
            (Some(index), delta) => (index as isize + delta).clamp(0, last as isize) as usize,
            (None, _) => 0,
        };
        self.cursor = self.row_key(&self.rows[next]);
        self.cursor_index = next;
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        cx.notify();
    }

    fn set_collapsed(&mut self, group: Group, collapsed: bool, cx: &mut Context<'_, Self>) {
        let changed = if collapsed {
            self.collapsed.insert(group)
        } else {
            self.collapsed.remove(&group)
        };
        if !changed {
            return;
        }
        // Lo que se pliega con el cursor dentro se lo queda.
        if collapsed
            && self
                .cursor_row()
                .is_some_and(|(_, row)| row.group() == group)
        {
            self.cursor = Some(rows::group_key(group));
        }
        self.rebuild();
        cx.notify();
    }

    fn set_dir_collapsed(
        &mut self,
        group: Group,
        dir: usize,
        collapsed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(path) = self.dir_path(dir).map(str::to_owned) else {
            return;
        };
        if collapsed && self.cursor_under(group, &path) {
            self.cursor = Some(rows::dir_key(group, &path));
        }
        let changed = if collapsed {
            self.collapsed_dirs.insert((group, path))
        } else {
            self.collapsed_dirs.remove(&(group, path))
        };
        if changed {
            self.rebuild();
            cx.notify();
        }
    }

    /// El cursor está en `group` por debajo de la carpeta `path`.
    fn cursor_under(&self, group: Group, path: &str) -> bool {
        let inside = |other: &str| {
            other
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
        };
        match self.cursor_row() {
            Some((
                _,
                Row::Dir {
                    group: own, dir, ..
                },
            )) => own == group && self.dir_path(dir).is_some_and(inside),
            Some((
                _,
                Row::File {
                    group: own, index, ..
                },
            )) => {
                own == group
                    && self
                        .status
                        .as_ref()
                        .and_then(|status| status.files.get(index))
                        .is_some_and(|file| inside(&file.path))
            }
            _ => false,
        }
    }

    pub(super) fn toggle_dir(&mut self, group: Group, dir: usize, cx: &mut Context<'_, Self>) {
        let collapsed = self
            .dir_path(dir)
            .is_some_and(|path| self.collapsed_dirs.contains(&(group, path.to_owned())));
        self.set_dir_collapsed(group, dir, !collapsed, cx);
    }

    pub(super) fn toggle_group(&mut self, group: Group, cx: &mut Context<'_, Self>) {
        let collapsed = self.collapsed.contains(&group);
        self.set_collapsed(group, !collapsed, cx);
    }

    /// ←: pliega el grupo o la carpeta, o sube a la fila padre.
    pub(super) fn collapse_cursor(&mut self, cx: &mut Context<'_, Self>) {
        let Some((index, row)) = self.cursor_row() else {
            return;
        };
        match row {
            Row::Group {
                group,
                expanded: true,
                ..
            } => self.set_collapsed(group, true, cx),
            Row::Dir {
                group,
                dir,
                expanded: true,
                ..
            } => self.set_dir_collapsed(group, dir, true, cx),
            Row::Dir { .. } | Row::File { .. } => {
                if let Some(key) = self.parent_row(index).and_then(|row| self.row_key(&row)) {
                    self.select(key, cx);
                }
            }
            Row::Group { .. } => {}
        }
    }

    /// →: despliega el grupo o la carpeta, o baja a su primer hijo.
    pub(super) fn expand_cursor(&mut self, cx: &mut Context<'_, Self>) {
        match self.cursor_row() {
            Some((_, Row::Group { expanded: true, .. } | Row::Dir { expanded: true, .. })) => {
                self.move_cursor(1, cx);
            }
            Some((_, Row::Group { group, .. })) => self.set_collapsed(group, false, cx),
            Some((_, Row::Dir { group, dir, .. })) => self.set_dir_collapsed(group, dir, false, cx),
            Some((_, Row::File { .. })) | None => {}
        }
    }

    /// Enter: diff del archivo, o plegar/desplegar el grupo. Con una
    /// confirmación abierta, la acepta.
    pub(super) fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.accept_confirm(cx);
            return;
        }
        match self.cursor_row() {
            Some((_, Row::Group { group, .. })) => self.toggle_group(group, cx),
            Some((_, Row::Dir { group, dir, .. })) => self.toggle_dir(group, dir, cx),
            Some((_, row @ Row::File { .. })) => self.run(row, RowAction::OpenDiff, window, cx),
            None => {}
        }
    }

    /// Acción de teclado sobre la fila seleccionada.
    pub(super) fn run_on_cursor(
        &mut self,
        action: RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some((_, row)) = self.cursor_row() {
            self.run(row, action, window, cx);
        }
    }

    /// Esc: cierra la confirmación, quita el filtro o devuelve el foco a la
    /// terminal.
    pub(super) fn escape(&mut self, cx: &mut Context<'_, Self>) {
        if self.confirm.is_some() {
            self.cancel_confirm(cx);
        } else if self.filter.is_some() {
            self.clear_filter(cx);
        } else {
            cx.emit(GitEvent::Dismiss);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(group: Group) -> Row {
        Row::Group {
            group,
            count: 1,
            expanded: true,
        }
    }

    fn file(index: usize) -> Row {
        Row::File {
            group: Group::Changes,
            index,
            depth: 1,
        }
    }

    #[test]
    fn a_vanished_row_leaves_the_cursor_nearby() {
        let rows = [
            group(Group::Staged),
            file(0),
            file(1),
            group(Group::Changes),
            file(2),
        ];
        // La siguiente ocupa su sitio.
        assert_eq!(fallback(&rows, 2), Some(2));
        // Era la última de su grupo: sube al archivo de encima.
        assert_eq!(fallback(&rows, 3), Some(2));
        // Era la última de la lista.
        assert_eq!(fallback(&rows, 9), Some(4));
        // Solo quedan cabeceras plegadas.
        assert_eq!(fallback(&[group(Group::Staged)], 3), Some(0));
        assert_eq!(fallback(&[], 3), None);
    }
}
