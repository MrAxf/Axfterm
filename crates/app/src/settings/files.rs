//! Sección Archivos: qué muestra el explorador y reglas de apertura por tipo
//! de archivo (propias, editables, e integradas, de solo lectura).

use axf_config::FileRule;
use axf_ui::components::{Button, ControlSize, IconButton, Pill, SwitchField, TextField, Tone};
use axf_ui::gpui::component::input::{InputEvent, InputState, Textarea, TextareaState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::controls::{error, hint, row, section_title};
use super::rule_form::RuleForm;

/// Ayuda del editor de acciones.
const ACTIONS_HELP: &str = "Una acción por línea: «Etiqueta | comando». «*» al principio marca \
     la predeterminada (doble clic o Enter) y «| carpeta» al final arranca en la carpeta del \
     archivo. Marcadores: {path} {rel} {dir} {name} {stem} {root} {tag}.";

/// Acción de un botón de fila.
type RowAction = Box<dyn Fn(&mut SettingsView, &mut Window, &mut Context<'_, SettingsView>)>;

/// Regla en edición.
pub(super) struct RuleEditor {
    /// `None` al crear una nueva.
    original: Option<String>,
    name: Entity<InputState>,
    patterns: Entity<InputState>,
    actions: Entity<TextareaState>,
    error: Option<String>,
}

impl SettingsView {
    fn open_rule_editor(
        &mut self,
        rule: Option<&FileRule>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let form = rule.map(RuleForm::from_rule).unwrap_or_default();
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Nombre visible, p. ej. Docker Compose (prod)")
                .default_value(form.name.clone())
        });
        let patterns = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Patrones separados por comas, p. ej. docker-compose*.yml")
                .default_value(form.patterns.clone())
        });
        let actions = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx)
                .placeholder("* Levantar | docker compose -f {path} up -d")
                .default_value(form.actions.clone());
            state.set_auto_grow(3, 10, cx);
            state
        });
        for state in [&name, &patterns] {
            cx.subscribe_in(state, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_rule_editor(window, cx);
                }
            })
            .detach();
        }
        name.update(cx, |state, cx| state.focus(window, cx));
        self.rule_editor = Some(RuleEditor {
            original: rule.map(|rule| rule.id.clone()),
            name,
            patterns,
            actions,
            error: None,
        });
        self.rule_error = None;
        cx.notify();
    }

    fn apply_rule_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = &self.rule_editor else {
            return;
        };
        let form = RuleForm {
            name: editor.name.read(cx).value().to_string(),
            patterns: editor.patterns.read(cx).value().to_string(),
            actions: editor.actions.read(cx).value().to_string(),
        };
        let original = editor.original.clone();
        match self.draft.save_rule(original.as_deref(), &form) {
            Ok(_) => self.close_rule_editor(window, cx),
            Err(message) => {
                if let Some(editor) = &mut self.rule_editor {
                    editor.error = Some(message);
                }
            }
        }
        cx.notify();
    }

    fn close_rule_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.rule_editor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn rule_result(&mut self, result: Result<(), String>, cx: &mut Context<'_, Self>) {
        self.rule_error = result.err();
        cx.notify();
    }

    pub(super) fn render_files(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let files = self.draft.config().files.clone();
        let switch = |id: &'static str,
                      label: &'static str,
                      checked: bool,
                      cx: &mut Context<'_, Self>,
                      apply: fn(&mut super::draft::SettingsDraft, bool)| {
            let view = cx.entity().downgrade();
            SwitchField::new(id)
                .checked(checked)
                .label(label)
                .on_click(move |checked, _, cx| {
                    view.update(cx, |this, cx| {
                        apply(&mut this.draft, *checked);
                        cx.notify();
                    })
                    .ok();
                })
        };
        let hidden = switch(
            "settings-files-hidden",
            "Mostrar archivos ocultos",
            files.show_hidden,
            cx,
            |draft, value| draft.set_files_show_hidden(value),
        );
        let gitignore = switch(
            "settings-files-gitignore",
            "Ocultar lo que ignora .gitignore",
            files.respect_gitignore,
            cx,
            |draft, value| draft.set_files_respect_gitignore(value),
        );
        let builtin = switch(
            "settings-files-builtin",
            "Usar las reglas integradas",
            files.builtin_rules,
            cx,
            |draft, value| draft.set_files_builtin_rules(value),
        );
        let count = files.rules.len();
        let user_rows: Vec<AnyElement> = files
            .rules
            .iter()
            .enumerate()
            .map(|(index, rule)| self.user_rule_row(index, count, rule, cx))
            .collect();
        let builtin_rows: Vec<AnyElement> = axf_files::builtin_rules()
            .into_iter()
            .enumerate()
            .map(|(index, rule)| self.builtin_rule_row(index, rule, files.builtin_rules, cx))
            .collect();
        let editor = self.render_rule_editor(cx);
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Archivos",
                "Explorador del panel derecho y comandos para abrir cada tipo de archivo en una \
                 terminal nueva del proyecto.",
                cx,
            ))
            .child(row("Ocultos", None, hidden, cx))
            .child(row(
                ".gitignore",
                Some("En WSL se ocultan node_modules, target, __pycache__ y .venv."),
                gitignore,
                cx,
            ))
            .child(row(
                "Excluir",
                Some("Nombres que nunca se muestran, separados por comas."),
                TextField::new(self.files_exclude.clone())
                    .aria_label("Patrones excluidos")
                    .full_width(),
                cx,
            ))
            .child(subheading("Reglas propias", cx))
            .child(hint(
                "Tienen prioridad sobre las integradas, en este orden. Gana la primera cuyo \
                 patrón coincide con el nombre (o con la ruta relativa si lleva «/»).",
                cx,
            ))
            .when_some(self.rule_error.clone(), |this, message| {
                this.child(error(message, cx))
            })
            .when_some(editor, |this, editor| this.child(editor))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .pt(metrics.spacing_sm())
                    .children(user_rows),
            )
            .child(
                div().pt(metrics.spacing_md()).child(
                    Button::new("settings-rule-new", "Nueva regla")
                        .icon(icons::PLUS)
                        .disabled(self.rule_editor.is_some())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_rule_editor(None, window, cx);
                        })),
                ),
            )
            .child(subheading("Reglas integradas", cx))
            .child(row("Integradas", None, builtin, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xxs())
                    .pt(metrics.spacing_sm())
                    .children(builtin_rows),
            )
            .into_any_element()
    }

    fn user_rule_row(
        &self,
        index: usize,
        count: usize,
        rule: &FileRule,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let id = rule.id.clone();
        let button = |name: &'static str,
                      icon: &'static str,
                      tooltip: &'static str,
                      disabled: bool,
                      cx: &mut Context<'_, Self>,
                      run: RowAction| {
            IconButton::new(format!("settings-rule-{name}-{index}"), icon)
                .size(ControlSize::Xs)
                .tooltip(tooltip)
                .aria_label(tooltip)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)))
                .into_any_element()
        };
        let (up, down, edit, copy, delete) = (id.clone(), id.clone(), id.clone(), id.clone(), id);
        let editing = self.rule_editor.is_some();
        let buttons = vec![
            button(
                "up",
                icons::CHEVRON_UP,
                "Subir (más prioridad)",
                index == 0,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.move_rule(&up, -1);
                    this.rule_result(Ok(()), cx);
                }),
            ),
            button(
                "down",
                icons::CHEVRON_DOWN,
                "Bajar",
                index + 1 == count,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.move_rule(&down, 1);
                    this.rule_result(Ok(()), cx);
                }),
            ),
            button(
                "edit",
                icons::RENAME,
                "Editar",
                editing,
                cx,
                Box::new(move |this, window, cx| {
                    let rule = this
                        .draft
                        .config()
                        .files
                        .rules
                        .iter()
                        .find(|rule| rule.id == edit)
                        .cloned();
                    this.open_rule_editor(rule.as_ref(), window, cx);
                }),
            ),
            button(
                "duplicate",
                icons::DUPLICATE,
                "Duplicar",
                false,
                cx,
                Box::new(move |this, _, cx| {
                    let rule = this
                        .draft
                        .config()
                        .files
                        .rules
                        .iter()
                        .find(|rule| rule.id == copy)
                        .cloned();
                    let result = match rule {
                        Some(rule) => this.draft.copy_rule(&rule, " (copia)").map(|_| ()),
                        None => Ok(()),
                    };
                    this.rule_result(result, cx);
                }),
            ),
            button(
                "delete",
                icons::CLOSE,
                "Borrar",
                false,
                cx,
                Box::new(move |this, _, cx| {
                    this.draft.delete_rule(&delete);
                    this.rule_result(Ok(()), cx);
                }),
            ),
        ];
        rule_card(rule, None, buttons, false, cx)
    }

    fn builtin_rule_row(
        &self,
        index: usize,
        rule: FileRule,
        enabled: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let copy = rule.clone();
        let button = IconButton::new(format!("settings-builtin-copy-{index}"), icons::DUPLICATE)
            .size(ControlSize::Xs)
            .tooltip("Copiar a reglas propias para personalizarla")
            .aria_label("Copiar a reglas propias")
            .on_click(cx.listener(move |this, _, _, cx| {
                let result = this.draft.copy_rule(&copy, " (personalizada)").map(|_| ());
                this.rule_result(result, cx);
            }))
            .into_any_element();
        rule_card(&rule, Some("Integrada"), vec![button], !enabled, cx)
    }

    fn render_rule_editor(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let editor = self.rule_editor.as_ref()?;
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let title = if editor.original.is_some() {
            "Editar regla"
        } else {
            "Nueva regla"
        };
        let label = |text: &'static str| {
            div()
                .text_size(metrics.font_size * 0.75)
                .text_color(ui.muted)
                .child(text)
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(metrics.spacing_sm())
                .mt(metrics.spacing_sm())
                .p(metrics.spacing_md())
                .rounded(metrics.radius_md())
                .border_1()
                .border_color(ui.accent_muted)
                .bg(ui.surface)
                .child(
                    div()
                        .text_size(metrics.font_size * 0.875)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(label("Nombre"))
                .child(
                    TextField::new(editor.name.clone())
                        .aria_label("Nombre de la regla")
                        .full_width(),
                )
                .child(label("Patrones"))
                .child(
                    TextField::new(editor.patterns.clone())
                        .aria_label("Patrones")
                        .full_width(),
                )
                .child(label("Acciones"))
                .child(Textarea::new(&editor.actions).aria_label("Acciones"))
                .child(
                    div()
                        .text_size(metrics.font_size * 0.75)
                        .text_color(ui.subtle)
                        .child(ACTIONS_HELP),
                )
                .when_some(editor.error.clone(), |this, message| {
                    this.child(error(message, cx))
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(metrics.spacing_sm())
                        .child(
                            Button::new("settings-rule-cancel", "Cancelar")
                                .ghost()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_rule_editor(window, cx);
                                })),
                        )
                        .child(
                            Button::new("settings-rule-apply", "Aplicar")
                                .primary()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_rule_editor(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// Subtítulo dentro de la sección.
fn subheading(text: &'static str, cx: &Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    div()
        .pt(metrics.spacing_lg())
        .text_size(metrics.font_size * 0.9375)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
        .into_any_element()
}

/// Tarjeta de una regla: nombre, patrones, acciones y botones.
fn rule_card(
    rule: &FileRule,
    badge: Option<&'static str>,
    buttons: Vec<AnyElement>,
    dimmed: bool,
    cx: &Context<'_, SettingsView>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let actions = rule
        .actions
        .iter()
        .map(|action| action.label.as_str())
        .collect::<Vec<_>>()
        .join(" · ");
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .px(metrics.spacing_sm())
        .py(metrics.spacing_xs())
        .rounded(metrics.radius_md())
        .border_1()
        .border_color(ui.border.opacity(0.5))
        .when(dimmed, |this| this.opacity(0.55))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_xs())
                        .child(
                            div()
                                .text_size(metrics.font_size * 0.875)
                                .font_weight(FontWeight::MEDIUM)
                                .child(rule.name.clone()),
                        )
                        .when_some(badge, |this, badge| {
                            this.child(Pill::new(badge, Tone::Neutral))
                        }),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.font_size * 0.75)
                        .text_color(ui.subtle)
                        .child(rule.patterns.join(", ")),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(metrics.font_size * 0.75)
                        .text_color(ui.muted)
                        .child(actions),
                ),
        )
        .children(buttons)
        .into_any_element()
}
