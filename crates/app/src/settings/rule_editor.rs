//! Editor de regla de apertura dentro de su tarjeta: patrones en chips y una
//! fila por acción (predeterminada, etiqueta, comando y dónde arranca).

use axf_config::{ActionCwd, FileAction, FileRule};
use axf_ui::components::{Button, ControlSize, IconButton, text_tooltip};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::draft::changes::Target;
use super::draft::form::{FormError, FormField, RuleForm};
use super::fields::{error_of, input, labelled};
use super::{Editor, SettingsView, chips};

/// Marcadores que se sustituyen al lanzar una acción.
const MARKERS: [&str; 7] = [
    "{path}", "{rel}", "{dir}", "{name}", "{stem}", "{root}", "{tag}",
];

/// Regla en edición.
pub(super) struct RuleEditor {
    /// `None` al crear una nueva.
    pub(super) original: Option<String>,
    name: Entity<InputState>,
    patterns: Vec<String>,
    pattern_input: Entity<InputState>,
    actions: Vec<ActionRow>,
    /// Último comando enfocado: ahí se insertan los marcadores.
    command: Option<Entity<InputState>>,
    pub(super) error: Option<FormError>,
}

/// Acción en edición.
struct ActionRow {
    label: Entity<InputState>,
    command: Entity<InputState>,
    cwd: ActionCwd,
    default: bool,
}

impl SettingsView {
    pub(super) fn edit_rule(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(rule) = self.draft.rule(id).cloned() {
            self.open_rule_editor(Some(&rule), window, cx);
        }
    }

    /// Abre el editor vacío (`None`) o con una regla.
    pub(super) fn open_rule_editor(
        &mut self,
        rule: Option<&FileRule>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut form = rule.map(RuleForm::from_rule).unwrap_or_default();
        if form.actions.is_empty() {
            form.actions.push(FileAction {
                label: String::new(),
                command: String::new(),
                cwd: ActionCwd::Root,
                default: true,
            });
        }
        let name = self.editor_input("Docker Compose (prod)", form.name, window, cx);
        let pattern_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("docker-compose*.yml"));
        cx.subscribe_in(&pattern_input, window, |this, input, event, window, cx| {
            if chips::commits(event, input, cx) {
                this.commit_patterns(window, cx);
            }
            cx.notify();
        })
        .detach();
        let actions: Vec<ActionRow> = form
            .actions
            .into_iter()
            .map(|action| self.action_row(action, window, cx))
            .collect();
        name.update(cx, |state, cx| state.focus(window, cx));
        self.editor = Some(Editor::Rule(RuleEditor {
            original: rule.map(|rule| rule.id.clone()),
            name,
            patterns: form.patterns,
            pattern_input,
            command: actions.first().map(|action| action.command.clone()),
            actions,
            error: None,
        }));
        cx.notify();
    }

    fn action_row(
        &self,
        action: FileAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> ActionRow {
        let label = self.editor_input("Etiqueta", action.label, window, cx);
        let command =
            self.editor_input("docker compose -f {path} up -d", action.command, window, cx);
        cx.subscribe(&command, |this, input, event, _| {
            if matches!(event, InputEvent::Focus)
                && let Some(Editor::Rule(editor)) = &mut this.editor
            {
                editor.command = Some(input);
            }
        })
        .detach();
        ActionRow {
            label,
            command,
            cwd: action.cwd,
            default: action.default,
        }
    }

    /// Pasa a chips lo escrito en el campo de patrones.
    fn commit_patterns(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(Editor::Rule(editor)) = &mut self.editor else {
            return;
        };
        for pattern in chips::take(&editor.pattern_input, window, cx) {
            if !editor.patterns.contains(&pattern) {
                editor.patterns.push(pattern);
            }
        }
    }

    pub(super) fn apply_rule(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Target> {
        self.commit_patterns(window, cx);
        let Some(Editor::Rule(editor)) = &mut self.editor else {
            return None;
        };
        let form = RuleForm {
            name: editor.name.read(cx).value().to_string(),
            patterns: editor.patterns.clone(),
            actions: editor
                .actions
                .iter()
                .map(|action| FileAction {
                    label: action.label.read(cx).value().to_string(),
                    command: action.command.read(cx).value().to_string(),
                    cwd: action.cwd,
                    default: action.default,
                })
                .collect(),
        };
        match self.draft.save_rule(editor.original.as_deref(), &form) {
            Ok(id) => Some(Target::Rule(id)),
            Err(error) => {
                editor.error = Some(error);
                None
            }
        }
    }

    /// Cambia el editor de regla abierto.
    fn update_rule(&mut self, change: impl FnOnce(&mut RuleEditor), cx: &mut Context<'_, Self>) {
        if let Some(Editor::Rule(editor)) = &mut self.editor {
            change(editor);
            cx.notify();
        }
    }

    fn add_action(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let row = self.action_row(
            FileAction {
                label: String::new(),
                command: String::new(),
                cwd: ActionCwd::Root,
                default: false,
            },
            window,
            cx,
        );
        row.label.update(cx, |state, cx| state.focus(window, cx));
        self.update_rule(|editor| editor.actions.push(row), cx);
    }

    fn insert_marker(
        &mut self,
        marker: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(Editor::Rule(editor)) = &self.editor
            && let Some(command) = editor.command.clone()
        {
            command.update(cx, |state, cx| {
                state.insert(marker, window, cx);
                state.focus(window, cx);
            });
        }
    }

    pub(super) fn rule_fields(
        &self,
        editor: &RuleEditor,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let error = editor.error.as_ref();
        let name = error_of(error, FormField::Name);
        let patterns = error_of(error, FormField::Patterns);
        let actions = error_of(error, FormField::Actions);
        let only = editor.actions.len() == 1;
        let rows: Vec<AnyElement> = editor
            .actions
            .iter()
            .enumerate()
            .map(|(index, action)| render_action(index, action, only, window, cx))
            .collect();
        vec![
            labelled(
                "Nombre",
                input(
                    &editor.name,
                    "Nombre de la regla",
                    false,
                    name.is_some(),
                    window,
                    cx,
                ),
                None,
                name,
                cx,
            ),
            labelled(
                "Patrones",
                chips::field(
                    "settings-rule-patterns",
                    &editor.patterns,
                    &editor.pattern_input,
                    patterns.is_some(),
                    |this, index, _, cx| {
                        this.update_rule(
                            |editor| {
                                editor.patterns.remove(index);
                            },
                            cx,
                        );
                    },
                    window,
                    cx,
                ),
                Some("Con «*» y «?». Si lleva «/», se compara con la ruta relativa"),
                patterns,
                cx,
            ),
            labelled(
                "Acciones",
                div()
                    .flex()
                    .flex_col()
                    .gap(metrics.spacing_xs())
                    .children(rows)
                    .into_any_element(),
                None,
                actions,
                cx,
            ),
            markers(cx),
        ]
    }
}

/// Fila de una acción.
fn render_action(
    index: usize,
    action: &ActionRow,
    only: bool,
    window: &Window,
    cx: &mut Context<'_, SettingsView>,
) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let on = action.default;
    let (place, place_help) = match action.cwd {
        ActionCwd::Root => ("raíz", "Arranca en la raíz del proyecto"),
        ActionCwd::FileDir => ("carpeta", "Arranca en la carpeta del archivo"),
    };
    let radio = metrics.font_size;
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .child(
            div()
                .id(("settings-action-default", index))
                .flex_shrink_0()
                .size(metrics.control_height_xs())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .tooltip(text_tooltip(if on {
                    "Predeterminada: doble clic o Enter"
                } else {
                    "Hacer predeterminada"
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_rule(
                        |editor| {
                            for (other, action) in editor.actions.iter_mut().enumerate() {
                                action.default = other == index;
                            }
                        },
                        cx,
                    );
                }))
                .child(
                    div()
                        .size(radio)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(metrics.radius_full())
                        .border_1()
                        .border_color(if on { ui.accent } else { ui.subtle })
                        .when(on, |this| {
                            this.child(
                                div()
                                    .size(radio * 0.5)
                                    .rounded(metrics.radius_full())
                                    .bg(ui.accent),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .w(metrics.font_size * 9.5)
                .child(input(&action.label, "Etiqueta", false, false, window, cx)),
        )
        .child(input(&action.command, "Comando", true, false, window, cx))
        .child(
            div()
                .id(("settings-action-cwd", index))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .w(metrics.font_size * 5.2)
                .h(metrics.control_height_sm())
                .rounded(metrics.radius_md())
                .bg(ui.ghost_hover)
                .hover(|this| this.bg(ui.ghost_active).text_color(ui.text))
                .text_size(metrics.text_sm())
                .text_color(ui.muted)
                .cursor_pointer()
                .tooltip(text_tooltip(place_help))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_rule(
                        |editor| {
                            if let Some(action) = editor.actions.get_mut(index) {
                                action.cwd = match action.cwd {
                                    ActionCwd::Root => ActionCwd::FileDir,
                                    ActionCwd::FileDir => ActionCwd::Root,
                                };
                            }
                        },
                        cx,
                    );
                }))
                .child(place),
        )
        .child(
            IconButton::new(format!("settings-action-remove-{index}"), icons::CLOSE)
                .size(ControlSize::Xs)
                .tooltip("Quitar acción")
                .aria_label("Quitar acción")
                .disabled(only)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_rule(
                        |editor| {
                            let removed = editor.actions.remove(index);
                            if editor.command.as_ref() == Some(&removed.command) {
                                editor.command =
                                    editor.actions.first().map(|action| action.command.clone());
                            }
                        },
                        cx,
                    );
                })),
        )
        .into_any_element()
}

/// «Añadir acción» y los marcadores que se insertan en el comando.
fn markers(cx: &mut Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let mono = theme::state(cx).fonts.mono.clone();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(metrics.spacing_xs())
        .text_size(metrics.text_xs())
        .text_color(ui.subtle)
        .child(
            Button::new("settings-action-add", "Añadir acción")
                .xsmall()
                .secondary()
                .icon(icons::PLUS)
                .on_click(cx.listener(|this, _, window, cx| this.add_action(window, cx))),
        )
        .child(div().pl(metrics.spacing_sm()).child("Insertar"))
        .children(MARKERS.into_iter().enumerate().map(|(index, marker)| {
            div()
                .id(("settings-marker", index))
                .px(metrics.spacing_xs())
                .rounded(metrics.radius_sm())
                .bg(ui.ghost_hover)
                .hover(|this| this.bg(ui.ghost_active).text_color(ui.text))
                .font_family(mono.clone())
                .text_color(ui.muted)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.insert_marker(marker, window, cx);
                }))
                .child(marker)
        }))
        .into_any_element()
}
