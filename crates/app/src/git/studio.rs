//! Studio: lleva la sección Git a un estado concreto para capturarlo.

use axf_ui::gpui::{Context, Window};

use super::rows::Row;
use super::{GitView, RowAction, StudioStep};

/// Estado de la sección en una escena.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioGit {
    /// Lista plana.
    List,
    /// Árbol con el cursor en un archivo.
    Tree,
    /// Selector de ramas abierto.
    Branches,
    /// Descarte por confirmar.
    Discard,
    /// Filtrada a un agente y con las acciones de una fila a la vista.
    Filter,
    /// Tarjeta del último commit.
    Card,
    /// Asistente de commit.
    Commit(StudioStep),
}

impl GitView {
    /// Pone la sección en `state`, partiendo de cero.
    pub(crate) fn studio_show(
        &mut self,
        state: StudioGit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.close_branches(window, cx);
        self.confirm = None;
        self.filter = None;
        let tree = matches!(state, StudioGit::Tree);
        self.model
            .update(cx, |model, cx| model.set_git_tree_view(tree, cx));
        self.graph.update(cx, |graph, cx| graph.hide_card(cx));
        self.sync(cx);
        self.rebuild();
        match state {
            StudioGit::List | StudioGit::Tree => {}
            StudioGit::Branches => self.open_branches(false, window, cx),
            StudioGit::Discard => self.studio_discard(window, cx),
            StudioGit::Filter => self.studio_filter(cx),
            StudioGit::Card => self
                .graph
                .update(cx, |graph, cx| graph.studio_show_card(cx)),
            StudioGit::Commit(step) => {
                self.focus_commit(window, cx);
                if let Some(draft) = self.draft() {
                    draft
                        .wizard
                        .clone()
                        .update(cx, |wizard, cx| wizard.studio_show(step, window, cx));
                }
            }
        }
        cx.notify();
    }

    fn studio_discard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let row = self.rows.iter().copied().find(
            |row| matches!(row, Row::File { group, .. } if RowAction::Discard.applies(*group)),
        );
        if let Some(row) = row {
            self.cursor = self.row_key(&row);
            self.run(row, RowAction::Discard, window, cx);
        }
    }

    /// Lo que tocó el agente sembrado, con una fila como bajo el ratón.
    fn studio_filter(&mut self, cx: &mut Context<'_, Self>) {
        let tab = {
            let model = self.model.read(cx);
            model
                .workspace
                .tabs()
                .map(|(tab, _)| tab)
                .find(|tab| model.agent_changes(*tab).is_some())
        };
        if let Some(tab) = tab {
            self.show_agent(tab, "Claude Code".to_owned(), cx);
        }
        self.hovered = self
            .rows
            .iter()
            .position(|row| matches!(row, Row::File { .. }));
    }
}
