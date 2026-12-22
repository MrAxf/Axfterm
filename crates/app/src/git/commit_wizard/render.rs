//! Pintado del asistente de commit: cabecera, píldoras de paso, contenido
//! del paso, vista previa del mensaje y botonera.

use axf_git::conventional::{COMMIT_TYPES, ConventionalCommit, GITMOJIS, HEADER_LIMIT, Severity};
use axf_ui::components::{
    Button, ControlSize, Icon, IconButton, IconSize, SurfaceExt as _, TextArea, TextField,
    text_tooltip,
};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, relative, transparent_black,
};
use axf_ui::{icons, theme};

use super::steps::{Field, Step};
use super::{CommitWizard, CommitWizardEvent, emoji_at, suggested};
use crate::actions::{GIT_COMMIT_CONTEXT, commit as nav};
use crate::dialog_frame::{self as frame, OnClick, StepState, key_hint as hint};
use crate::git::parts;

/// Texto de una línea que se recorta con «…».
fn ellipsis() -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}

/// Etiqueta de un campo, con «· opcional» si lo es.
fn label(text: &'static str, note: Option<String>, cx: &Context<'_, CommitWizard>) -> Div {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .gap(metrics.spacing_xs())
        .text_size(metrics.palette_detail_size())
        .child(
            div()
                .text_color(ui.muted)
                .font_weight(FontWeight::MEDIUM)
                .child(text),
        )
        .when_some(note, |this, note| {
            this.child(div().text_color(ui.subtle).child(format!("· {note}")))
        })
}

impl CommitWizard {
    fn render_steps(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let mut row = frame::context_row(cx);
        for step in Step::ALL {
            let index = step.index();
            if index > 0 {
                row = row.child(frame::step_separator(cx));
            }
            let state = if step == self.step {
                StepState::Current
            } else if index <= self.reached {
                StepState::Done
            } else {
                StepState::Pending
            };
            let go: OnClick = Box::new(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.go(step, window, cx)),
            );
            row = row.child(frame::step_pill(
                format!("commit-step-{index}"),
                index + 1,
                step.title(),
                state,
                Some(("Ir a este paso", go)),
                cx,
            ));
        }
        row.into_any_element()
    }

    fn render_type_card(&self, index: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let (kind, detail) = COMMIT_TYPES[index];
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let selected = index == self.type_cursor;
        div()
            .id(("commit-type", index))
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_sm())
            .py(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .cursor_pointer()
            .map(|this| {
                if selected {
                    this.bg(ui.ghost_hover)
                        .border_color(ui.accent_muted)
                        .shadow(vec![metrics.focus_glow(ui.glow)])
                } else {
                    this.bg(ui.background.opacity(0.55))
                        .border_color(ui.divider)
                        .hover(|this| this.border_color(ui.border))
                }
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.choose_type(index, cx);
                window.focus(&this.focus, cx);
                if event.click_count() == 2 {
                    this.next_step(window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_center()
                    .w(metrics.control_height_xs())
                    .child(emoji_at(suggested(index))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(metrics.text_md())
                            .font_family(theme::state(cx).fonts.mono.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.text)
                            .child(kind),
                    )
                    .child(
                        ellipsis()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child(detail),
                    ),
            )
            .into_any_element()
    }

    fn render_emoji(&self, cursor: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let selected = cursor == self.emoji_cursor;
        let gitmoji = cursor.checked_sub(1).and_then(|index| GITMOJIS.get(index));
        div()
            .id(("commit-emoji", cursor))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(metrics.control_height_sm())
            .min_w(metrics.control_height_sm())
            .px(metrics.spacing_xs())
            .rounded(metrics.radius_md())
            .border_1()
            .cursor_pointer()
            .text_size(metrics.palette_detail_size())
            .map(|this| {
                if selected {
                    this.bg(ui.accent_soft)
                        .border_color(ui.accent_muted)
                        .text_color(ui.text)
                } else {
                    this.bg(ui.background.opacity(0.55))
                        .border_color(transparent_black())
                        .text_color(ui.muted)
                        .hover(|this| this.bg(ui.ghost_active))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_emoji(cursor, cx);
                window.focus(&this.focus, cx);
            }))
            .map(|this| match gitmoji {
                Some(gitmoji) => this
                    .tooltip(text_tooltip(format!(
                        "{} {}",
                        gitmoji.description, gitmoji.code
                    )))
                    .child(gitmoji.emoji),
                None => this.child("Sin icono"),
            })
            .into_any_element()
    }

    fn render_type_step(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let rows = (0..COMMIT_TYPES.len()).step_by(2).map(|start| {
            let second = start + 1;
            div()
                .flex()
                .gap(metrics.spacing_xs())
                // Dos celdas iguales aunque la última fila tenga un solo tipo.
                .children([start, second].map(|index| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(index < COMMIT_TYPES.len(), |this| {
                            this.child(self.render_type_card(index, cx))
                        })
                }))
        });
        let rows: Vec<Div> = rows.collect();
        let mut note = self
            .emoji_cursor
            .checked_sub(1)
            .and_then(|index| GITMOJIS.get(index))
            .map_or("sin icono", |gitmoji| gitmoji.description)
            .to_owned();
        if self.emoji_cursor == suggested(self.type_cursor) {
            note.push_str(" (sugerido)");
        }
        let emojis: Vec<AnyElement> = (0..=GITMOJIS.len())
            .map(|cursor| self.render_emoji(cursor, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .child(label("Icono", Some(note), cx))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(metrics.spacing_xs())
                            .children(emojis),
                    ),
            )
            .into_any_element()
    }

    /// Mensaje de error de `field`, si es el que falla.
    fn error_of(&self, field: Field) -> Option<String> {
        self.invalid
            .as_ref()
            .filter(|problem| problem.field == field)
            .map(|problem| problem.message.clone())
    }

    /// Caja de un campo: halo de acento enfocada, rojo si falla.
    fn field_box(
        &self,
        field: Field,
        window: &Window,
        cx: &Context<'_, Self>,
        content: AnyElement,
    ) -> Div {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let invalid = self.error_of(field).is_some();
        parts::well(self.is_field_focused(field, window, cx), cx)
            .when(invalid, |this| {
                this.border_color(ui.danger.opacity(0.4))
                    .shadow(vec![metrics.focus_glow(ui.danger.opacity(0.2))])
            })
            .child(div().flex_1().min_w_0().child(content))
    }

    fn line_input(
        &self,
        field: Field,
        name: &'static str,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Div {
        let Some(input) = self.input_of(field) else {
            return div();
        };
        let input = TextField::new(input.clone())
            .size(ControlSize::Md)
            .borderless()
            .aria_label(name)
            .full_width()
            .into_any_element();
        let mono = matches!(field, Field::Scope | Field::Token(_) | Field::Value(_));
        self.field_box(field, window, cx, input).when(mono, |this| {
            this.font_family(theme::state(cx).fonts.mono.clone())
        })
    }

    /// Campo con etiqueta y ayuda debajo; el error sustituye a la ayuda.
    fn labelled(
        &self,
        field: Field,
        name: &'static str,
        optional: bool,
        help: &'static str,
        content: Div,
        cx: &Context<'_, Self>,
    ) -> Div {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let error = self.error_of(field);
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(metrics.spacing_xs())
            .child(label(name, optional.then(|| "opcional".to_owned()), cx))
            .child(content)
            .child(
                div()
                    .text_size(metrics.palette_meta_size())
                    .text_color(if error.is_some() {
                        ui.danger
                    } else {
                        ui.subtle
                    })
                    .child(SharedString::from(error.unwrap_or_else(|| help.to_owned()))),
            )
    }

    fn render_message_step(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let scope = self.labelled(
            Field::Scope,
            "Ámbito",
            true,
            "Parte afectada",
            self.line_input(Field::Scope, "Ámbito", window, cx),
            cx,
        );
        let description = self.labelled(
            Field::Description,
            "Descripción",
            false,
            "En imperativo y sin punto final",
            self.line_input(Field::Description, "Descripción", window, cx),
            cx,
        );
        let area = TextArea::new(self.body.clone())
            .size(ControlSize::Md)
            .borderless()
            .aria_label("Cuerpo")
            .into_any_element();
        let body = self.labelled(
            Field::Body,
            "Cuerpo",
            true,
            "Motivo y contexto",
            self.field_box(Field::Body, window, cx, area),
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(metrics.spacing_md())
                    .child(scope.flex_shrink_0().w(metrics.commit_token_width()))
                    .child(description.flex_1()),
            )
            .child(body)
            .into_any_element()
    }

    /// Interruptor «Cambio incompatible» en tarjeta.
    fn render_breaking(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let on = self.breaking;
        let focused = self.breaking_focus.is_focused(window);
        let (track_width, track_height) = metrics.switch_track();
        let inset = metrics.switch_inset();
        div()
            .id("commit-breaking")
            .track_focus(&self.breaking_focus)
            .flex()
            .items_center()
            .gap(metrics.spacing_md())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm())
            .rounded(metrics.radius_lg())
            .border_1()
            .cursor_pointer()
            .map(|this| {
                if on {
                    this.bg(ui.warning.opacity(0.13))
                        .border_color(ui.warning.opacity(0.45))
                } else {
                    this.bg(ui.background.opacity(0.55))
                        .border_color(ui.divider)
                }
            })
            .when(focused, |this| {
                this.border_color(ui.accent_muted)
                    .shadow(vec![metrics.focus_glow(ui.glow)])
            })
            .on_click(cx.listener(|this, _, window, cx| this.toggle_breaking(window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(metrics.text_md())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.text)
                            .child("Cambio incompatible"),
                    )
                    .child(
                        div()
                            .text_size(metrics.palette_meta_size())
                            .text_color(ui.subtle)
                            .child("Rompe la compatibilidad (MAJOR): añade ! a la cabecera"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .when(on, |this| this.justify_end())
                    .w(track_width)
                    .h(track_height)
                    .px(inset)
                    .rounded(metrics.radius_full())
                    .bg(if on { ui.warning } else { ui.ghost_active })
                    .child(
                        div()
                            .size(track_height - inset * 2.0)
                            .rounded(metrics.radius_full())
                            .bg(if on { ui.background } else { ui.muted }),
                    ),
            )
            .into_any_element()
    }

    fn render_footer_row(
        &self,
        index: usize,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let error = self
            .error_of(Field::Token(index))
            .or_else(|| self.error_of(Field::Value(index)));
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .child(
                        self.line_input(Field::Token(index), "Token del footer", window, cx)
                            .flex_shrink_0()
                            .w(metrics.commit_token_width()),
                    )
                    .child(
                        self.line_input(Field::Value(index), "Valor del footer", window, cx)
                            .flex_1(),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("commit-footer-x-{index}")),
                            icons::CLOSE,
                        )
                        .size(ControlSize::Sm)
                        .icon_size(IconSize::Xs)
                        .tooltip("Quitar footer")
                        .on_click(cx.listener(
                            move |this, _, window, cx| this.remove_footer(index, window, cx),
                        )),
                    ),
            )
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.danger)
                        .child(error),
                )
            })
            .into_any_element()
    }

    fn render_details_step(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let breaking = self.render_breaking(window, cx);
        let note = self.breaking.then(|| {
            self.labelled(
                Field::Note,
                "Qué deja de funcionar",
                true,
                "Va en el footer BREAKING CHANGE",
                self.line_input(Field::Note, "Qué deja de funcionar", window, cx),
                cx,
            )
        });
        let footers: Vec<AnyElement> = (0..self.footers.len())
            .map(|index| self.render_footer_row(index, window, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(breaking)
            .children(note)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .child(label("Footers", Some("opcional".to_owned()), cx))
                    .children(footers)
                    .child(
                        div().flex().child(
                            Button::new("commit-add-footer", "Añadir footer")
                                .icon(icons::PLUS)
                                .ghost()
                                .small()
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_footer(window, cx)),
                                ),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// Mensaje tal como quedará, con la longitud de la cabecera y avisos.
    fn render_preview(&self, draft: &ConventionalCommit, cx: &Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let header = draft.header();
        let length = header.chars().count();
        let message = draft.message();
        let rest: Vec<Div> = message
            .trim_end()
            .lines()
            .skip(1)
            .map(|line| div().min_h(metrics.spacing_md()).child(line.to_owned()))
            .collect();
        let missing = draft.description.trim().is_empty();
        let warnings = draft
            .validate()
            .into_iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .map(|issue| {
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .text_size(metrics.palette_meta_size())
                    .text_color(ui.warning)
                    .child(
                        Icon::new(icons::ALERT_TRIANGLE)
                            .size(IconSize::Xs)
                            .color(ui.warning),
                    )
                    .child(issue.message)
            });
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_xs())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm())
            .rounded(metrics.radius_lg())
            .bg(ui.background)
            .border_1()
            .border_color(ui.divider)
            .child(
                label("Vista previa", None, cx).child(div().flex_1()).child(
                    div()
                        .id("commit-length")
                        .text_size(metrics.palette_meta_size())
                        .text_color(if length > HEADER_LIMIT {
                            ui.warning
                        } else {
                            ui.subtle
                        })
                        .tooltip(text_tooltip("Longitud de la cabecera"))
                        .child(format!("{length}/{HEADER_LIMIT}")),
                ),
            )
            .child(
                div()
                    .id("commit-preview")
                    .max_h(metrics.commit_preview_height())
                    .overflow_y_scroll()
                    .font_family(theme::state(cx).fonts.mono.clone())
                    .text_size(metrics.palette_detail_size())
                    .text_color(ui.muted)
                    .whitespace_normal()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui.text)
                            .child(div().min_w_0().child(header))
                            .when(missing, |this| {
                                this.child(
                                    div()
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(ui.subtle)
                                        .child("descripción…"),
                                )
                            }),
                    )
                    .children(rest),
            )
            .children(warnings)
            .into_any_element()
    }

    fn subtitle(&self) -> String {
        let staged = match self.context.staged {
            0 => "nada preparado".to_owned(),
            1 => "1 archivo preparado".to_owned(),
            count => format!("{count} archivos preparados"),
        };
        format!(
            "{} · {staged} en {}",
            self.step.subtitle(),
            self.context.branch
        )
    }

    fn render_buttons(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let busy = self.context.busy;
        let last = self.step.next().is_none();
        let hints = match self.step {
            Step::Type => vec![
                hint("↑↓←→", "tipo", cx),
                hint("alt+←→", "icono", cx),
                hint("ctrl+enter", "commit", cx),
            ],
            Step::Message => vec![hint("tab", "campo", cx), hint("ctrl+enter", "commit", cx)],
            Step::Details => vec![hint("tab", "campo", cx)],
        };
        let first = self.step.previous().is_none();
        let back = Button::new("commit-back", if first { "Cancelar" } else { "Atrás" })
            .ghost()
            .shortcut("escape")
            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
            .into_any_element();
        let primary = if last {
            Button::new(
                "commit-confirm",
                if busy { "Confirmando…" } else { "Commit" },
            )
            .icon(icons::GIT_COMMIT)
            .primary()
            .spinning(busy)
            .shortcut("ctrl-enter")
            .disabled(busy || self.context.staged == 0)
            .tooltip(if self.context.staged == 0 {
                "No hay cambios preparados"
            } else {
                "Confirmar lo preparado"
            })
            .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx)))
        } else {
            Button::new("commit-next", "Siguiente")
                .primary()
                .shortcut("enter")
                .on_click(cx.listener(|this, _, window, cx| this.next_step(window, cx)))
        }
        .into_any_element();
        frame::footer(hints, vec![back, primary], cx)
    }
}

impl Render for CommitWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let draft = self.draft(cx);
        let header = frame::header(
            icons::GIT_COMMIT,
            "Nuevo commit",
            self.subtitle(),
            None,
            cx.listener(|_, _, _, cx| cx.emit(CommitWizardEvent::Dismiss)),
            cx,
        );
        let steps = self.render_steps(cx);
        let content = match self.step {
            Step::Type => self.render_type_step(cx),
            Step::Message => self.render_message_step(window, cx),
            Step::Details => self.render_details_step(window, cx),
        };
        let preview = self.render_preview(&draft, cx);
        let buttons = self.render_buttons(cx);
        div()
            .id("git-commit-wizard")
            .key_context(GIT_COMMIT_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.move_type(0, 1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.move_type(0, -1, cx)))
            .on_action(cx.listener(|this, _: &nav::Right, _, cx| this.move_type(1, 0, cx)))
            .on_action(cx.listener(|this, _: &nav::Left, _, cx| this.move_type(-1, 0, cx)))
            .on_action(cx.listener(|this, _: &nav::NextIcon, _, cx| this.move_emoji(1, cx)))
            .on_action(cx.listener(|this, _: &nav::PreviousIcon, _, cx| this.move_emoji(-1, cx)))
            .on_action(
                cx.listener(|this, _: &nav::FocusNext, window, cx| this.cycle_field(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &nav::FocusPrevious, window, cx| {
                this.cycle_field(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &nav::Advance, window, cx| this.advance(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Confirm, window, cx| this.confirm(window, cx)))
            .flex()
            .flex_col()
            .w(metrics.commit_dialog_width())
            .max_w(relative(0.94))
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(header)
            .child(steps)
            .child(
                div()
                    .id("commit-content")
                    .px(metrics.spacing_lg())
                    // Hueco para que el scroll no recorte el halo.
                    .py(metrics.spacing_xs())
                    .max_h(window.viewport_size().height * 0.5)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(content),
            )
            .child(
                div()
                    .px(metrics.spacing_lg())
                    .pt(metrics.spacing_sm())
                    .child(preview),
            )
            .child(buttons)
    }
}
