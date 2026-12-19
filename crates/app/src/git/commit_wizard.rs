//! Asistente de commit según Conventional Commits 1.0.0, en un modal: tipo
//! → icono (gitmoji) → ámbito → descripción → cuerpo → cambio incompatible
//! (→ nota, solo si lo es) → footers → vista previa.
//!
//! Teclado: ↑/↓ eligen en las listas, Enter avanza, Esc retrocede (en el
//! primer paso cierra el modal) y Ctrl+Enter confirma desde cualquier paso
//! si el mensaje es válido. La vista Git es dueña del asistente: cerrar el
//! modal conserva el borrador; tras un commit correcto llama a
//! [`CommitWizard::finish`], que lo vacía y cierra el modal.
//!
//! La composición y la validación del mensaje viven en
//! `axf_git::conventional`; aquí solo está la navegación y el pintado.

use axf_git::conventional::{
    COMMIT_TYPES, ConventionalCommit, Footer, GITMOJIS, HEADER_LIMIT, Issue, Severity,
    suggested_gitmoji,
};
use axf_ui::components::{
    Button, ControlSize, Icon, IconButton, IconSize, ListRow, Pill, SurfaceExt as _, TextArea,
    TextField, Tone,
};
use axf_ui::gpui::component::input::{InputEvent, InputState, TextareaState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use crate::actions::{GIT_COMMIT_CONTEXT, commit as nav};

/// Pasos del asistente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Type,
    Icon,
    Scope,
    Description,
    Body,
    Breaking,
    /// Qué deja de funcionar (solo con cambio incompatible).
    BreakingNote,
    Footers,
    Preview,
}

impl Step {
    const ALL: [Self; 9] = [
        Self::Type,
        Self::Icon,
        Self::Scope,
        Self::Description,
        Self::Body,
        Self::Breaking,
        Self::BreakingNote,
        Self::Footers,
        Self::Preview,
    ];

    /// Pasos que se recorren: sin cambio incompatible no hay nota.
    fn path(breaking: bool) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(move |step| breaking || *step != Self::BreakingNote)
    }

    /// Posición del paso en el recorrido (0 si no está en él).
    fn index(self, breaking: bool) -> usize {
        Self::path(breaking)
            .position(|step| step == self)
            .unwrap_or(0)
    }

    /// Pasos del recorrido.
    fn count(breaking: bool) -> usize {
        Self::path(breaking).count()
    }

    fn next(self, breaking: bool) -> Option<Self> {
        Self::path(breaking).nth(self.index(breaking) + 1)
    }

    fn previous(self, breaking: bool) -> Option<Self> {
        Self::path(breaking).nth(self.index(breaking).checked_sub(1)?)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Type => "Tipo",
            Self::Icon => "Icono (gitmoji)",
            Self::Scope => "Ámbito (opcional)",
            Self::Description => "Descripción",
            Self::Body => "Cuerpo (opcional)",
            Self::Breaking => "¿Cambio incompatible?",
            Self::BreakingNote => "Qué deja de funcionar (opcional)",
            Self::Footers => "Footers (opcional)",
            Self::Preview => "Vista previa",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Type => "↑↓ elige · Enter sigue",
            Self::Icon => "Va tras los dos puntos: feat: ✨ … · «Sin icono» lo quita",
            Self::Scope => "Parte afectada (parser, api…); Enter vacío lo salta",
            Self::Description => "Resumen en imperativo y sin punto final",
            Self::Body => "Motivo y contexto; Ctrl+Enter sigue",
            Self::Breaking => "Añade ! a la cabecera y el footer BREAKING CHANGE",
            Self::BreakingNote => "Va en el footer BREAKING CHANGE; Enter sigue aunque esté vacío",
            Self::Footers => "Token y valor, p. ej. Refs · #123; Enter vacío sigue",
            Self::Preview => "Enter confirma · Esc vuelve",
        }
    }
}

/// Eventos hacia la sección Git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommitWizardEvent {
    /// Confirmar con este mensaje.
    Submit(String),
    /// Cerrar el modal (Esc en el primer paso, Cancelar o tras confirmar).
    Dismiss,
}

/// Asistente de commit.
pub(crate) struct CommitWizard {
    step: Step,
    type_cursor: usize,
    /// 0 = sin icono; `n` = `GITMOJIS[n - 1]`.
    emoji_cursor: usize,
    /// El usuario eligió icono: ya no se sugiere al cambiar de tipo.
    emoji_chosen: bool,
    /// 0 = no, 1 = sí.
    breaking_cursor: usize,
    footers: Vec<Footer>,
    scope: Entity<InputState>,
    description: Entity<InputState>,
    body: Entity<TextareaState>,
    breaking_note: Entity<InputState>,
    footer_token: Entity<InputState>,
    footer_value: Entity<InputState>,
    focus: FocusHandle,
    /// Desplazamiento de las listas (tipo, icono).
    scroll: ScrollHandle,
    /// Hay cambios preparados.
    can_commit: bool,
    /// Commit en curso.
    busy: bool,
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

/// Qué hace Enter en cada campo de una línea.
#[derive(Clone, Copy)]
enum Field {
    /// Avanza al paso siguiente.
    Advance,
    /// Token de footer: pasa al valor.
    FooterToken,
    /// Valor de footer: añade el footer.
    FooterValue,
}

impl CommitWizard {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut field = |placeholder: &'static str, kind: Field, cx: &mut Context<'_, Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            cx.subscribe_in(&input, window, move |this, _, event, window, cx| {
                if let InputEvent::PressEnter { secondary, .. } = event {
                    if *secondary {
                        this.confirm(window, cx);
                        return;
                    }
                    match kind {
                        Field::Advance => this.advance(window, cx),
                        Field::FooterToken => this.footer_token_enter(window, cx),
                        Field::FooterValue => this.footer_value_enter(window, cx),
                    }
                }
            })
            .detach();
            input
        };
        let scope = field("api, parser, ui…", Field::Advance, cx);
        let description = field("añade el selector de ramas", Field::Advance, cx);
        let breaking_note = field("Qué deja de funcionar (opcional)", Field::Advance, cx);
        let footer_token = field("Refs", Field::FooterToken, cx);
        let footer_value = field("#123", Field::FooterValue, cx);
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder("Explica el porqué del cambio")
        });
        cx.subscribe_in(&body, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter {
                secondary: true, ..
            } = event
            {
                this.advance(window, cx);
            }
        })
        .detach();
        Self {
            step: Step::Type,
            type_cursor: 0,
            emoji_cursor: 0,
            emoji_chosen: false,
            breaking_cursor: 0,
            footers: Vec::new(),
            scope,
            description,
            body,
            breaking_note,
            footer_token,
            footer_value,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            can_commit: false,
            busy: false,
        }
    }

    /// Estado que decide si se puede confirmar.
    pub(crate) fn set_state(&mut self, can_commit: bool, busy: bool, cx: &mut Context<'_, Self>) {
        if self.can_commit != can_commit || self.busy != busy {
            self.can_commit = can_commit;
            self.busy = busy;
            cx.notify();
        }
    }

    /// Se eligió «Sí» en el cambio incompatible.
    fn breaking(&self) -> bool {
        self.breaking_cursor == 1
    }

    /// Borrador con lo escrito hasta ahora.
    fn draft(&self, cx: &App) -> ConventionalCommit {
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let breaking = self.breaking_cursor == 1;
        ConventionalCommit {
            kind: COMMIT_TYPES
                .get(self.type_cursor)
                .map(|(kind, _)| (*kind).to_owned())
                .unwrap_or_default(),
            scope: value(&self.scope),
            emoji: self
                .emoji_cursor
                .checked_sub(1)
                .and_then(|index| GITMOJIS.get(index))
                .map(|gitmoji| gitmoji.emoji.to_owned())
                .unwrap_or_default(),
            description: value(&self.description),
            body: self.body.read(cx).value().to_string(),
            breaking,
            breaking_note: if breaking {
                value(&self.breaking_note)
            } else {
                String::new()
            },
            footers: with_pending(&self.footers, self.pending_footer(cx)),
        }
    }

    /// Footer escrito en los campos sin haber pulsado Enter (`None` si
    /// ambos están vacíos).
    fn pending_footer(&self, cx: &App) -> Option<Footer> {
        let token = self.footer_token.read(cx).value().trim().to_owned();
        let value = self.footer_value.read(cx).value().trim().to_owned();
        (!token.is_empty() || !value.is_empty()).then_some(Footer { token, value })
    }

    /// Pasa a la lista el footer escrito si está completo y vacía los
    /// campos. Devuelve si lo añadió.
    fn commit_pending_footer(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        match self.pending_footer(cx) {
            Some(footer) if !footer.token.is_empty() && !footer.value.is_empty() => {
                self.footers.push(footer);
                for input in [&self.footer_token, &self.footer_value] {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// Cabecera del borrador si ya tiene descripción (para el panel).
    pub(crate) fn pending_header(&self, cx: &App) -> Option<String> {
        let draft = self.draft(cx);
        (!draft.description.trim().is_empty()).then(|| draft.header())
    }

    /// Vuelve al primer paso con el borrador vacío.
    pub(crate) fn reset(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for input in [
            &self.scope,
            &self.description,
            &self.breaking_note,
            &self.footer_token,
            &self.footer_value,
        ] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.body
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.footers.clear();
        self.type_cursor = 0;
        self.emoji_cursor = 0;
        self.emoji_chosen = false;
        self.breaking_cursor = 0;
        self.step = Step::Type;
        cx.notify();
    }

    /// Tras un commit correcto: vacía el borrador y cierra el modal.
    pub(crate) fn finish(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.reset(window, cx);
        cx.emit(CommitWizardEvent::Dismiss);
    }

    /// Enfoca el control del paso actual.
    pub(crate) fn focus_step(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let focus =
            |input: &Entity<InputState>, window: &mut Window, cx: &mut Context<'_, Self>| {
                input.update(cx, |input, cx| input.focus(window, cx));
            };
        match self.step {
            Step::Scope => focus(&self.scope, window, cx),
            Step::Description => focus(&self.description, window, cx),
            Step::Body => self.body.update(cx, |input, cx| input.focus(window, cx)),
            Step::BreakingNote => focus(&self.breaking_note, window, cx),
            Step::Footers => focus(&self.footer_token, window, cx),
            Step::Type | Step::Icon | Step::Breaking | Step::Preview => {
                window.focus(&self.focus, cx)
            }
        }
    }

    fn go(&mut self, step: Step, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.step = step;
        match step {
            Step::Type => self.scroll.scroll_to_item(self.type_cursor),
            Step::Icon => self.scroll.scroll_to_item(self.emoji_cursor),
            _ => {}
        }
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Enter: valida el paso y pasa al siguiente.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.step {
            // Sugiere el gitmoji del tipo mientras no se haya elegido otro.
            Step::Type if !self.emoji_chosen => {
                self.emoji_cursor = COMMIT_TYPES
                    .get(self.type_cursor)
                    .and_then(|(kind, _)| suggested_gitmoji(kind))
                    .map_or(0, |index| index + 1);
            }
            Step::Icon => self.emoji_chosen = true,
            Step::Footers => {
                self.commit_pending_footer(window, cx);
            }
            Step::Description if self.description.read(cx).value().trim().is_empty() => return,
            Step::Preview => {
                self.confirm(window, cx);
                return;
            }
            _ => {}
        }
        if let Some(next) = self.step.next(self.breaking()) {
            self.go(next, window, cx);
        }
    }

    /// Esc: paso anterior; en el primero, suelta el foco.
    fn back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.step.previous(self.breaking()) {
            Some(previous) => self.go(previous, window, cx),
            None => cx.emit(CommitWizardEvent::Dismiss),
        }
    }

    /// Ctrl+Enter o «Commit»: confirma si el mensaje es válido; si no, va a
    /// la vista previa para enseñar los errores.
    pub(crate) fn confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let draft = self.draft(cx);
        if !draft.is_valid() {
            self.go(Step::Preview, window, cx);
            return;
        }
        if self.busy {
            return;
        }
        cx.emit(CommitWizardEvent::Submit(draft.message()));
    }

    /// ↑/↓ en las listas.
    fn move_choice(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let (cursor, len) = match self.step {
            Step::Type => (&mut self.type_cursor, COMMIT_TYPES.len()),
            Step::Icon => (&mut self.emoji_cursor, GITMOJIS.len() + 1),
            Step::Breaking => (&mut self.breaking_cursor, 2),
            _ => return,
        };
        *cursor = (*cursor as isize + delta).rem_euclid(len as isize) as usize;
        let cursor = *cursor;
        if self.step == Step::Icon {
            self.emoji_chosen = true;
        }
        self.scroll.scroll_to_item(cursor);
        cx.notify();
    }

    fn footer_token_enter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let empty = |input: &Entity<InputState>| input.read(cx).value().trim().is_empty();
        if empty(&self.footer_token) && empty(&self.footer_value) {
            self.advance(window, cx);
        } else {
            self.footer_value
                .update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn footer_value_enter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let token = self.footer_token.read(cx).value().trim().is_empty();
        let value = self.footer_value.read(cx).value().trim().is_empty();
        match (token, value) {
            (true, true) => self.advance(window, cx),
            (false, false) => {
                self.commit_pending_footer(window, cx);
                self.footer_token
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            (true, false) => self
                .footer_token
                .update(cx, |input, cx| input.focus(window, cx)),
            (false, true) => {}
        }
    }

    fn remove_footer(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        if index < self.footers.len() {
            self.footers.remove(index);
            cx.notify();
        }
    }
}

/// Footers añadidos más el que está a medio escribir, al final.
fn with_pending(footers: &[Footer], pending: Option<Footer>) -> Vec<Footer> {
    footers.iter().cloned().chain(pending).collect()
}

impl CommitWizard {
    fn render_choices(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let rows: Vec<AnyElement> = match self.step {
            Step::Type => COMMIT_TYPES
                .iter()
                .enumerate()
                .map(|(index, (kind, detail))| {
                    let this = this.clone();
                    ListRow::new(SharedString::from(format!("commit-type-{kind}")), *kind)
                        .detail(*detail)
                        .selected(index == self.type_cursor)
                        .on_click(move |_, window, cx| {
                            this.update(cx, |this, cx| {
                                this.type_cursor = index;
                                this.advance(window, cx);
                            })
                            .ok();
                        })
                        .into_any_element()
                })
                .collect(),
            Step::Icon => std::iter::once(("∅", "Sin icono", ""))
                .chain(
                    GITMOJIS
                        .iter()
                        .map(|gitmoji| (gitmoji.emoji, gitmoji.description, gitmoji.code)),
                )
                .enumerate()
                .map(|(index, (emoji, label, code))| {
                    let this = this.clone();
                    ListRow::new(
                        SharedString::from(format!("commit-emoji-{index}")),
                        format!("{emoji}   {label}"),
                    )
                    .detail(code)
                    .selected(index == self.emoji_cursor)
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| {
                            this.emoji_cursor = index;
                            this.advance(window, cx);
                        })
                        .ok();
                    })
                    .into_any_element()
                })
                .collect(),
            _ => [
                ("No", "Compatible con lo anterior"),
                ("Sí", "Rompe la compatibilidad (MAJOR)"),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (label, detail))| {
                let this = this.clone();
                ListRow::new(
                    SharedString::from(format!("commit-breaking-{index}")),
                    label,
                )
                .detail(detail)
                .selected(index == self.breaking_cursor)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| {
                        this.breaking_cursor = index;
                        this.advance(window, cx);
                    })
                    .ok();
                })
                .into_any_element()
            })
            .collect(),
        };
        let metrics = theme::metrics(cx);
        div()
            .id(SharedString::from(format!(
                "commit-choices-{:?}",
                self.step
            )))
            .flex()
            .flex_col()
            .max_h(metrics.control_height_sm() * 9.0)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows)
            .into_any_element()
    }

    fn render_footers(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let this = cx.entity().downgrade();
        let added = self.footers.iter().enumerate().map(|(index, footer)| {
            let this = this.clone();
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .child(Pill::new(
                    format!("{}: {}", footer.token, footer.value),
                    Tone::Neutral,
                ))
                .child(
                    IconButton::new(
                        SharedString::from(format!("commit-footer-x-{index}")),
                        icons::CLOSE,
                    )
                    .size(ControlSize::Xs)
                    .icon_size(IconSize::Xs)
                    .tooltip("Quitar footer")
                    .on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.remove_footer(index, cx))
                            .ok();
                    }),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .children(added)
            .child(
                div()
                    .flex()
                    .gap(metrics.spacing_xs())
                    .child(
                        div().w(metrics.control_height_sm() * 3.5).child(
                            TextField::new(self.footer_token.clone())
                                .size(ControlSize::Sm)
                                .aria_label("Token del footer")
                                .full_width(),
                        ),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            TextField::new(self.footer_value.clone())
                                .size(ControlSize::Sm)
                                .aria_label("Valor del footer")
                                .full_width(),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_preview(&self, draft: &ConventionalCommit, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let issues = draft.validate();
        let issue_row = |issue: &Issue| {
            let (icon, color) = match issue.severity {
                Severity::Error => (icons::CIRCLE_X, ui.danger),
                Severity::Warning => (icons::ALERT_TRIANGLE, ui.warning),
            };
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_xs())
                .text_size(metrics.palette_detail_size())
                .text_color(ui.muted)
                .child(Icon::new(icon).size(IconSize::Sm).color(color))
                .child(issue.message.clone())
        };
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .child(
                div()
                    .p(metrics.spacing_sm())
                    .rounded(metrics.radius_md())
                    .bg(ui.background)
                    .border_1()
                    .border_color(ui.border)
                    .font_family(mono)
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.text)
                    .whitespace_normal()
                    .children(
                        draft
                            .message()
                            .trim_end()
                            .lines()
                            .map(|line| div().min_h(metrics.spacing_md()).child(line.to_owned()))
                            .collect::<Vec<_>>(),
                    ),
            )
            .children(issues.iter().map(issue_row))
            .into_any_element()
    }
}

impl Render for CommitWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mono = theme::state(cx).fonts.mono.clone();
        let draft = self.draft(cx);
        let valid = draft.is_valid();
        let header = draft.header();
        let header_len = header.chars().count();
        let step = self.step;
        let content = match step {
            Step::Type | Step::Icon | Step::Breaking => self.render_choices(cx),
            Step::BreakingNote => TextField::new(self.breaking_note.clone())
                .size(ControlSize::Md)
                .aria_label("Nota del cambio incompatible")
                .full_width()
                .into_any_element(),
            Step::Scope => TextField::new(self.scope.clone())
                .size(ControlSize::Md)
                .aria_label("Ámbito")
                .full_width()
                .into_any_element(),
            Step::Description => TextField::new(self.description.clone())
                .size(ControlSize::Md)
                .aria_label("Descripción")
                .full_width()
                .into_any_element(),
            Step::Body => TextArea::new(self.body.clone())
                .size(ControlSize::Md)
                .aria_label("Cuerpo")
                .into_any_element(),
            Step::Footers => self.render_footers(cx),
            Step::Preview => self.render_preview(&draft, cx),
        };
        let this = cx.entity().downgrade();
        let back = this.clone();
        let next = this.clone();
        let commit = this;
        let commit_disabled = !valid || !self.can_commit || self.busy;
        let breaking = self.breaking();
        let total = Step::count(breaking) - 1;
        let current = step.index(breaking);
        let progress = if step == Step::Preview {
            "Vista previa".to_owned()
        } else {
            format!("Paso {}/{total} · {}", current + 1, step.title())
        };
        // Barra de pasos: hechos y actual en acento, pendientes en borde.
        let strip = Step::path(breaking).enumerate().map(|(index, _)| {
            div()
                .flex_1()
                .h(metrics.hairline() * 3.0)
                .rounded(metrics.radius_full())
                .bg(if index <= current {
                    ui.accent
                } else {
                    ui.border
                })
        });
        let divider = ui.border.opacity(0.6);
        div()
            .id("git-commit-wizard")
            .key_context(GIT_COMMIT_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_choice(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_choice(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Advance, window, cx| this.advance(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Confirm, window, cx| this.confirm(window, cx)))
            .flex()
            .flex_col()
            .w(metrics.dialog_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .pt(metrics.spacing_md())
                    .pb(metrics.spacing_sm())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(metrics.spacing_sm())
                            .child(
                                Icon::new(icons::GIT_COMMIT)
                                    .size(IconSize::Md)
                                    .color(ui.accent),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(ui.text)
                                    .text_size(metrics.palette_label_size())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Nuevo commit"),
                            )
                            .child(
                                div()
                                    .text_size(metrics.palette_meta_size())
                                    .text_color(ui.subtle)
                                    .child("Conventional Commits 1.0.0"),
                            ),
                    )
                    .child(div().flex().gap(metrics.spacing_xxs()).children(strip))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(metrics.spacing_sm())
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(metrics.palette_detail_size())
                                    .text_color(ui.text)
                                    .child(progress),
                            )
                            .child(
                                div()
                                    .text_size(metrics.palette_meta_size())
                                    .text_color(if header_len > HEADER_LIMIT {
                                        ui.warning
                                    } else {
                                        ui.subtle
                                    })
                                    .child(format!("{header_len}/{HEADER_LIMIT}")),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .px(metrics.spacing_sm())
                            .py(metrics.spacing_xs())
                            .rounded(metrics.radius_md())
                            .bg(ui.background.opacity(0.5))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(mono)
                            .text_size(metrics.palette_detail_size())
                            .text_color(ui.muted)
                            .child(header),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child(step.hint()),
                    ),
            )
            .child(
                div()
                    .px(metrics.spacing_md())
                    .pb(metrics.spacing_md())
                    .child(content),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .px(metrics.spacing_md())
                    .py(metrics.spacing_sm())
                    .border_t_1()
                    .border_color(divider)
                    .bg(ui.background.opacity(0.35))
                    .child(
                        Button::new("commit-cancel", "Cancelar")
                            .ghost()
                            .tooltip("Cerrar; el borrador se conserva")
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(CommitWizardEvent::Dismiss)),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("commit-back", "Atrás")
                            .ghost()
                            .shortcut("escape")
                            .disabled(step == Step::Type)
                            .on_click(move |_, window, cx| {
                                back.update(cx, |this, cx| this.back(window, cx)).ok();
                            }),
                    )
                    .when(step != Step::Preview, |this| {
                        this.child(
                            Button::new("commit-next", "Siguiente")
                                .secondary()
                                .shortcut("enter")
                                .disabled(
                                    step == Step::Description
                                        && draft.description.trim().is_empty(),
                                )
                                .on_click(move |_, window, cx| {
                                    next.update(cx, |this, cx| this.advance(window, cx)).ok();
                                }),
                        )
                    })
                    .child(
                        Button::new("commit-confirm", if self.busy { "…" } else { "Commit" })
                            .icon(icons::GIT_COMMIT)
                            .primary()
                            .shortcut("ctrl-enter")
                            .disabled(commit_disabled)
                            .tooltip(if !self.can_commit {
                                "No hay cambios preparados"
                            } else if !valid {
                                "El mensaje no cumple Conventional Commits"
                            } else {
                                "Confirmar lo preparado"
                            })
                            .on_click(move |_, window, cx| {
                                commit.update(cx, |this, cx| this.confirm(window, cx)).ok();
                            }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_walk_in_order() {
        assert_eq!(Step::Type.previous(false), None);
        assert_eq!(Step::Type.next(false), Some(Step::Icon));
        assert_eq!(Step::Icon.next(false), Some(Step::Scope));
        assert_eq!(Step::Footers.next(false), Some(Step::Preview));
        assert_eq!(Step::Preview.next(false), None);
        assert_eq!(Step::Preview.index(false), 7);
        assert_eq!(Step::count(false), 8);
    }

    #[test]
    fn breaking_note_only_when_breaking() {
        assert_eq!(Step::Breaking.next(false), Some(Step::Footers));
        assert_eq!(Step::Footers.previous(false), Some(Step::Breaking));
        assert_eq!(Step::Breaking.next(true), Some(Step::BreakingNote));
        assert_eq!(Step::BreakingNote.next(true), Some(Step::Footers));
        assert_eq!(Step::Footers.previous(true), Some(Step::BreakingNote));
        assert_eq!(Step::BreakingNote.previous(true), Some(Step::Breaking));
        assert_eq!(Step::Preview.index(true), 8);
        assert_eq!(Step::count(true), 9);
    }

    #[test]
    fn pending_footer_goes_into_the_message() {
        let added = Footer {
            token: "Refs".into(),
            value: "#1".into(),
        };
        let pending = Footer {
            token: "Closes".into(),
            value: "#2".into(),
        };
        let draft = ConventionalCommit {
            kind: "fix".into(),
            description: "corrige".into(),
            footers: with_pending(&[added], Some(pending)),
            ..ConventionalCommit::default()
        };
        assert!(draft.message().ends_with("\n\nRefs: #1\nCloses: #2\n"));
    }
}
