//! Asistente de commit según Conventional Commits 1.0.0, en un modal de
//! tres pasos: tipo e icono › mensaje › detalles.
//!
//! Teclado: Enter avanza, Esc retrocede (en el primer paso cierra el modal),
//! Tab recorre los campos y Ctrl+Enter confirma desde cualquier paso; si
//! falta algo, va al campo que lo tiene. La vista Git es dueña del asistente
//! (uno por proyecto): cerrar el modal conserva el borrador y un commit
//! correcto llama a [`CommitWizard::finish`].
//!
//! La composición y la validación del mensaje viven en
//! `axf_git::conventional`; `steps` tiene los pasos y qué campo falla, y
//! `render`, el pintado.

mod render;
mod steps;

use axf_git::conventional::{
    COMMIT_TYPES, ConventionalCommit, Footer, GITMOJIS, suggested_gitmoji,
};
use axf_ui::gpui::component::input::{InputEvent, InputState, TextareaState};
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle,
    Window,
};

use steps::{Field, Problem, Step};

/// Columnas de la rejilla de tipos.
const TYPE_COLUMNS: isize = 2;

/// Eventos hacia la sección Git y la ventana.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommitWizardEvent {
    /// Confirmar con este mensaje.
    Submit(String),
    /// Cerrar el modal (Esc en el primer paso, Cancelar o tras confirmar).
    Dismiss,
}

/// Lo que el asistente cuenta del repo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CommitContext {
    /// Archivos preparados.
    pub(super) staged: usize,
    pub(super) branch: String,
    /// Commit en curso.
    pub(super) busy: bool,
}

/// Campos de un footer.
struct FooterInputs {
    token: Entity<InputState>,
    value: Entity<InputState>,
}

/// Asistente de commit.
pub(crate) struct CommitWizard {
    step: Step,
    /// Paso más avanzado que se ha visto: se puede volver a él.
    reached: usize,
    type_cursor: usize,
    /// 0 = sin icono; `n` = `GITMOJIS[n - 1]`.
    emoji_cursor: usize,
    /// El usuario eligió icono: ya no se sugiere al cambiar de tipo.
    emoji_chosen: bool,
    breaking: bool,
    scope: Entity<InputState>,
    description: Entity<InputState>,
    body: Entity<TextareaState>,
    note: Entity<InputState>,
    footers: Vec<FooterInputs>,
    focus: FocusHandle,
    /// Foco del interruptor de cambio incompatible.
    breaking_focus: FocusHandle,
    /// Desplazamiento del contenido del paso.
    scroll: ScrollHandle,
    invalid: Option<Problem>,
    context: CommitContext,
}

impl std::fmt::Debug for CommitWizard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitWizard")
            .field("step", &self.step)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CommitWizardEvent> for CommitWizard {}

impl Focusable for CommitWizard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Icono sugerido para el tipo `index` (posición en la fila de iconos).
fn suggested(index: usize) -> usize {
    COMMIT_TYPES
        .get(index)
        .and_then(|(kind, _)| suggested_gitmoji(kind))
        .map_or(0, |index| index + 1)
}

/// Emoji de la posición `cursor` de la fila de iconos (`""` sin icono).
fn emoji_at(cursor: usize) -> &'static str {
    cursor
        .checked_sub(1)
        .and_then(|index| GITMOJIS.get(index))
        .map_or("", |gitmoji| gitmoji.emoji)
}

impl CommitWizard {
    pub(super) fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let scope = Self::input("git, ui, core…", window, cx);
        let description = Self::input("añade el selector de ramas", window, cx);
        let note = Self::input("quita la opción…", window, cx);
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 8)
                .placeholder("Explica el porqué del cambio")
        });
        cx.subscribe(&body, |this, _, event, cx| this.edited(event, cx))
            .detach();
        let footer = Self::footer_inputs(window, cx);
        Self {
            step: Step::Type,
            reached: 0,
            type_cursor: 0,
            emoji_cursor: suggested(0),
            emoji_chosen: false,
            breaking: false,
            scope,
            description,
            body,
            note,
            footers: vec![footer],
            focus: cx.focus_handle(),
            breaking_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            invalid: None,
            context: CommitContext::default(),
        }
    }

    /// Campo de una línea. Enter y Ctrl+Enter no se escuchan como
    /// `PressEnter`: el campo propaga la tecla y llega como acción; atender
    /// las dos cosas avanzaría dos pasos.
    fn input(
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe(&input, |this, _, event, cx| this.edited(event, cx))
            .detach();
        input
    }

    fn footer_inputs(window: &mut Window, cx: &mut Context<'_, Self>) -> FooterInputs {
        FooterInputs {
            token: Self::input("Refs", window, cx),
            value: Self::input("#123", window, cx),
        }
    }

    /// Escribir quita el error; cualquier cambio repinta la vista previa y
    /// el halo del campo enfocado.
    fn edited(&mut self, event: &InputEvent, cx: &mut Context<'_, Self>) {
        if matches!(event, InputEvent::Change) {
            self.invalid = None;
        }
        cx.notify();
    }

    /// Preparados, rama y commit en curso.
    pub(super) fn set_context(&mut self, context: CommitContext, cx: &mut Context<'_, Self>) {
        if self.context != context {
            self.context = context;
            cx.notify();
        }
    }

    /// Borrador con lo escrito hasta ahora.
    fn draft(&self, cx: &App) -> ConventionalCommit {
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        ConventionalCommit {
            kind: COMMIT_TYPES
                .get(self.type_cursor)
                .map(|(kind, _)| (*kind).to_owned())
                .unwrap_or_default(),
            scope: value(&self.scope),
            emoji: emoji_at(self.emoji_cursor).to_owned(),
            description: value(&self.description),
            body: self.body.read(cx).value().to_string(),
            breaking: self.breaking,
            breaking_note: if self.breaking {
                value(&self.note)
            } else {
                String::new()
            },
            footers: self
                .footers
                .iter()
                .map(|footer| Footer {
                    token: value(&footer.token),
                    value: value(&footer.value),
                })
                .collect(),
        }
    }

    /// Cabecera del borrador si ya tiene descripción (para el panel).
    pub(super) fn pending_header(&self, cx: &App) -> Option<String> {
        let draft = self.draft(cx);
        (!draft.description.trim().is_empty()).then(|| draft.header())
    }

    /// Tras confirmar `sent`: cierra el modal y vacía el borrador, salvo que
    /// ya se esté escribiendo otro.
    pub(super) fn finish(&mut self, sent: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.draft(cx).message().trim() == sent.trim() {
            self.reset(window, cx);
        }
        cx.emit(CommitWizardEvent::Dismiss);
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for input in [&self.scope, &self.description, &self.note] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.body
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.footers = vec![Self::footer_inputs(window, cx)];
        self.type_cursor = 0;
        self.emoji_cursor = suggested(0);
        self.emoji_chosen = false;
        self.breaking = false;
        self.step = Step::Type;
        self.reached = 0;
        self.invalid = None;
        cx.notify();
    }

    /// Campo de una línea de `field`; el cuerpo y el interruptor no lo son.
    fn input_of(&self, field: Field) -> Option<&Entity<InputState>> {
        match field {
            Field::Scope => Some(&self.scope),
            Field::Description => Some(&self.description),
            Field::Note => Some(&self.note),
            Field::Token(index) => self.footers.get(index).map(|footer| &footer.token),
            Field::Value(index) => self.footers.get(index).map(|footer| &footer.value),
            Field::Body | Field::Breaking => None,
        }
    }

    fn focus_field(&self, field: Field, window: &mut Window, cx: &mut Context<'_, Self>) {
        match field {
            Field::Body => self.body.update(cx, |input, cx| input.focus(window, cx)),
            Field::Breaking => window.focus(&self.breaking_focus, cx),
            _ => {
                if let Some(input) = self.input_of(field) {
                    input.update(cx, |input, cx| input.focus(window, cx));
                }
            }
        }
    }

    fn is_field_focused(&self, field: Field, window: &Window, cx: &App) -> bool {
        match field {
            Field::Body => self.body.read(cx).focus_handle(cx).is_focused(window),
            Field::Breaking => self.breaking_focus.is_focused(window),
            _ => self
                .input_of(field)
                .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window)),
        }
    }

    fn fields(&self) -> Vec<Field> {
        Field::of(self.step, self.breaking, self.footers.len())
    }

    fn focused_field(&self, window: &Window, cx: &App) -> Option<Field> {
        self.fields()
            .into_iter()
            .find(|field| self.is_field_focused(*field, window, cx))
    }

    /// Enfoca el control del paso actual (al abrir el modal o cambiar de
    /// paso).
    pub(crate) fn focus_step(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(problem) = &self.invalid {
            self.focus_field(problem.field, window, cx);
            return;
        }
        match self.step {
            Step::Type => window.focus(&self.focus, cx),
            Step::Message if self.description.read(cx).value().is_empty() => {
                self.focus_field(Field::Scope, window, cx);
            }
            Step::Message => self.focus_field(Field::Description, window, cx),
            Step::Details => self.focus_field(Field::Breaking, window, cx),
        }
    }

    fn go(&mut self, step: Step, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.step = step;
        self.reached = self.reached.max(step.index());
        self.invalid = None;
        self.scroll = ScrollHandle::new();
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Enseña `problem` en su campo.
    fn show_problem(&mut self, problem: Problem, window: &mut Window, cx: &mut Context<'_, Self>) {
        let field = problem.field;
        if self.step != field.step() {
            self.go(field.step(), window, cx);
        }
        self.focus_field(field, window, cx);
        self.invalid = Some(problem);
        cx.notify();
    }

    /// Botón «Siguiente»: valida el paso y pasa al siguiente.
    fn next_step(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let problem = steps::problem(&self.draft(cx));
        if let Some(problem) = problem.filter(|problem| problem.field.step() == self.step) {
            self.show_problem(problem, window, cx);
        } else if let Some(next) = self.step.next() {
            self.go(next, window, cx);
        }
    }

    /// Enter: según dónde esté el foco, pasa de campo, alterna el
    /// interruptor, añade un footer o avanza.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.focused_field(window, cx) {
            Some(Field::Scope) => self.focus_field(Field::Description, window, cx),
            Some(Field::Breaking) => self.toggle_breaking(window, cx),
            Some(Field::Note) => self.focus_field(Field::Token(0), window, cx),
            Some(Field::Token(index)) => self.focus_field(Field::Value(index), window, cx),
            Some(Field::Value(index)) => {
                if index + 1 < self.footers.len() {
                    self.focus_field(Field::Token(index + 1), window, cx);
                } else if self.is_footer_complete(index, cx) {
                    self.add_footer(window, cx);
                }
            }
            Some(Field::Description | Field::Body) | None => self.next_step(window, cx),
        }
    }

    /// Esc: paso anterior; en el primero, cierra el modal.
    fn back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.step.previous() {
            Some(previous) => self.go(previous, window, cx),
            None => cx.emit(CommitWizardEvent::Dismiss),
        }
    }

    /// Ctrl+Enter o «Commit»: confirma o va al campo que lo impide.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let draft = self.draft(cx);
        if let Some(problem) = steps::problem(&draft) {
            self.show_problem(problem, window, cx);
        } else if !self.context.busy && draft.is_valid() {
            // Sin nada preparado, la sección avisa.
            cx.emit(CommitWizardEvent::Submit(draft.message()));
        }
    }

    /// Tab y Shift+Tab: campo siguiente o anterior del paso.
    fn cycle_field(&mut self, delta: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let fields = self.fields();
        if fields.is_empty() {
            return;
        }
        let current = self
            .focused_field(window, cx)
            .and_then(|field| fields.iter().position(|other| *other == field));
        let next = match current {
            Some(index) => (index as isize + delta).rem_euclid(fields.len() as isize) as usize,
            None if delta < 0 => fields.len() - 1,
            None => 0,
        };
        self.focus_field(fields[next], window, cx);
        cx.notify();
    }

    fn choose_type(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        self.type_cursor = index;
        if !self.emoji_chosen {
            self.emoji_cursor = suggested(index);
        }
        cx.notify();
    }

    fn choose_emoji(&mut self, cursor: usize, cx: &mut Context<'_, Self>) {
        self.emoji_cursor = cursor;
        self.emoji_chosen = true;
        cx.notify();
    }

    /// Flechas en la rejilla de tipos.
    fn move_type(&mut self, columns: isize, rows: isize, cx: &mut Context<'_, Self>) {
        if self.step != Step::Type {
            return;
        }
        let last = COMMIT_TYPES.len() as isize - 1;
        let next = self.type_cursor as isize + columns + rows * TYPE_COLUMNS;
        if (0..=last).contains(&next) {
            self.choose_type(next as usize, cx);
        }
    }

    /// Alt+←/→ en la fila de iconos.
    fn move_emoji(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.step != Step::Type {
            return;
        }
        let len = GITMOJIS.len() as isize + 1;
        self.choose_emoji(
            (self.emoji_cursor as isize + delta).rem_euclid(len) as usize,
            cx,
        );
    }

    fn toggle_breaking(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.breaking = !self.breaking;
        self.invalid = None;
        // Al activarlo, lo siguiente es contar qué deja de funcionar.
        self.focus_field(
            if self.breaking {
                Field::Note
            } else {
                Field::Breaking
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn is_footer_complete(&self, index: usize, cx: &App) -> bool {
        self.footers.get(index).is_some_and(|footer| {
            [&footer.token, &footer.value]
                .iter()
                .all(|input| !input.read(cx).value().trim().is_empty())
        })
    }

    fn add_footer(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let footer = Self::footer_inputs(window, cx);
        self.footers.push(footer);
        self.focus_field(Field::Token(self.footers.len() - 1), window, cx);
        cx.notify();
    }

    /// Quita un footer; siempre queda una fila para escribir otro.
    fn remove_footer(&mut self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        if index >= self.footers.len() {
            return;
        }
        self.footers.remove(index);
        if self.footers.is_empty() {
            self.footers.push(Self::footer_inputs(window, cx));
        }
        self.invalid = None;
        self.focus_field(Field::Token(index.min(self.footers.len() - 1)), window, cx);
        cx.notify();
    }
}

/// Paso que enseña una escena de Studio.
#[cfg(feature = "studio")]
#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioStep {
    Type,
    Message,
    /// Con el error de la descripción vacía.
    MessageError,
    Details,
}

#[cfg(feature = "studio")]
impl CommitWizard {
    /// Rellena un borrador de ejemplo y va a `step`.
    pub(super) fn studio_show(
        &mut self,
        step: StudioStep,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut set =
            |input: &Entity<InputState>, text: &'static str, cx: &mut Context<'_, Self>| {
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            };
        if !matches!(step, StudioStep::Type) {
            set(&self.scope, "git", cx);
            set(&self.description, "añade el selector de ramas", cx);
            set(&self.note, "quita la opción git.branch_menu", cx);
            set(&self.footers[0].token, "Refs", cx);
            set(&self.footers[0].value, "#123", cx);
            self.body.update(cx, |body, cx| {
                body.set_value(
                    "El menú no cabía con muchas ramas.\nAhora se busca escribiendo.",
                    window,
                    cx,
                );
            });
        }
        match step {
            StudioStep::Type => self.go(Step::Type, window, cx),
            StudioStep::Message => self.go(Step::Message, window, cx),
            StudioStep::MessageError => {
                self.description
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.go(Step::Message, window, cx);
                // `set_value` avisa del cambio al acabar y quitaría el error.
                cx.defer_in(window, |this, window, cx| this.confirm(window, cx));
            }
            StudioStep::Details => {
                self.breaking = true;
                self.go(Step::Details, window, cx);
            }
        }
    }
}
