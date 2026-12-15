//! Panel de ajustes: overlay que edita un borrador de `config.toml` con
//! vista previa en vivo, guarda con `Ctrl+S` conservando comentarios y avisa
//! si el archivo cambia por fuera.
//!
//! El estado puro vive en [`draft`]; cada sección es un módulo que pinta su
//! parte sobre [`SettingsView`].

mod agents;
mod appearance;
mod capture;
mod containers;
mod controls;
pub(crate) mod draft;
mod files;
mod footer;
mod git;
mod ports;
mod profiles;
pub(crate) mod rule_form;
mod shortcuts;
mod terminal;

use axf_config::ProfileId;
use axf_ui::components::{ControlSize, IconButton, Pill, SurfaceExt as _, Tone};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::component::select::{SearchableVec, SelectState};
use axf_ui::gpui::component::slider::SliderState;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use axf_ui::{icons, theme};

use crate::actions::{SETTINGS_CONTEXT, settings as nav};
use crate::model::{AppModel, ModelEvent, SaveOutcome, SaveRequest};
use draft::{ExternalOutcome, SettingsDraft, SettingsSection};

/// Eventos hacia la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsEvent {
    /// Cerrar el panel (los cambios sin guardar se descartan).
    Dismiss,
}

/// Confirmación pendiente.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirm {
    RestoreDefaults,
    DeleteProfile(ProfileId),
}

/// Lista de un selector de fuente.
type FontSelect = Entity<SelectState<SearchableVec<SharedString>>>;

/// Estados de los sliders.
struct Sliders {
    ui_size: Entity<SliderState>,
    ui_scale: Entity<SliderState>,
    term_size: Entity<SliderState>,
    line_height: Entity<SliderState>,
    scrollback: Entity<SliderState>,
    image_memory: Entity<SliderState>,
    scan: Entity<SliderState>,
}

/// Vista del panel.
pub(crate) struct SettingsView {
    model: Entity<AppModel>,
    draft: SettingsDraft,
    section: SettingsSection,
    focus: FocusHandle,
    saving: bool,
    sliders: Sliders,
    ui_font: FontSelect,
    term_font: FontSelect,
    editor: Option<profiles::ProfileEditor>,
    profile_error: Option<String>,
    /// Asistente de perfil SSH abierto sobre el panel.
    ssh_wizard: Option<(Entity<crate::ssh_wizard::SshWizard>, Subscription)>,
    shortcut_query: Entity<InputState>,
    files_exclude: Entity<InputState>,
    rule_editor: Option<files::RuleEditor>,
    rule_error: Option<String>,
    capture: Option<capture::Capture>,
    shortcut_error: Option<String>,
    confirm: Option<Confirm>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SettingsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsView")
            .field("section", &self.section)
            .field("dirty", &self.draft.is_dirty())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    pub(crate) fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (base, baseline) = model.read(cx).settings_base();
        let draft = SettingsDraft::new(base, baseline);
        let mut subscriptions = Vec::new();
        let sliders = controls::sliders(&draft, window, cx, &mut subscriptions);
        let families = axf_ui::fonts::families(&cx.text_system().all_font_names());
        let ui_font = controls::font_select(
            &families,
            draft.config().ui.font_family.as_deref(),
            window,
            cx,
        );
        let term_font = controls::font_select(
            &families,
            draft.config().terminal.font_family.as_deref(),
            window,
            cx,
        );
        subscriptions.push(controls::on_font(&ui_font, cx, |draft, family| {
            draft.set_ui_font(family);
        }));
        subscriptions.push(controls::on_font(&term_font, cx, |draft, family| {
            draft.set_terminal_font(family);
        }));
        let shortcut_query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filtrar acciones y atajos…"));
        subscriptions.push(cx.subscribe(&shortcut_query, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let files_exclude = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("*.log, node_modules")
                .default_value(draft.config().files.exclude.join(", "))
        });
        subscriptions.push(cx.subscribe(&files_exclude, |this, state, event, cx| {
            if matches!(event, InputEvent::Change) {
                let text = state.read(cx).value().to_string();
                this.draft.set_files_exclude(&text);
                cx.notify();
            }
        }));
        subscriptions.push(
            cx.subscribe_in(&model, window, |this, _, event, window, cx| {
                if *event == ModelEvent::ConfigFileChanged {
                    this.on_external_change(window, cx);
                }
            }),
        );
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            model,
            draft,
            section: SettingsSection::default(),
            focus,
            saving: false,
            sliders,
            ui_font,
            term_font,
            editor: None,
            profile_error: None,
            ssh_wizard: None,
            shortcut_query,
            files_exclude,
            rule_editor: None,
            rule_error: None,
            capture: None,
            shortcut_error: None,
            confirm: None,
            _subscriptions: subscriptions,
        }
    }

    /// Aplica el borrador como vista previa de la apariencia.
    fn preview(&mut self, cx: &mut Context<'_, Self>) {
        let config = self.draft.config().clone();
        self.model
            .update(cx, |model, cx| model.set_preview(Some(config), cx));
    }

    /// Lleva sliders y selectores al valor del borrador (tras recargar o
    /// restaurar valores por defecto).
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        controls::sync_sliders(&self.sliders, self.draft.config(), window, cx);
        controls::sync_font(
            &self.ui_font,
            self.draft.config().ui.font_family.as_deref(),
            window,
            cx,
        );
        controls::sync_font(
            &self.term_font,
            self.draft.config().terminal.font_family.as_deref(),
            window,
            cx,
        );
        let exclude = self.draft.config().files.exclude.join(", ");
        self.files_exclude
            .update(cx, |state, cx| state.set_value(exclude, window, cx));
    }

    /// Abre el panel directamente en `section` (p. ej. desde el aviso de una
    /// sección desactivada del panel derecho).
    pub(crate) fn show_section(&mut self, section: SettingsSection, cx: &mut Context<'_, Self>) {
        self.select_section(section, cx);
    }

    fn select_section(&mut self, section: SettingsSection, cx: &mut Context<'_, Self>) {
        self.cancel_capture(cx);
        self.section = section;
        cx.notify();
    }

    /// Esc cierra por capas: captura → editor → confirmación → panel.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.capture.is_some() {
            self.cancel_capture(cx);
        } else if self.editor.is_some() {
            self.close_editor(window, cx);
        } else if self.confirm.is_some() {
            self.confirm = None;
        } else {
            cx.emit(SettingsEvent::Dismiss);
        }
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.saving || self.capture.is_some() {
            return;
        }
        if self.editor.is_some() {
            self.draft.errors = vec!["Guarda o cancela el perfil en edición.".into()];
            cx.notify();
            return;
        }
        if !self.draft.validate() {
            cx.notify();
            return;
        }
        if !self.draft.is_dirty() && !self.draft.overwrite {
            self.draft.notice = Some("No hay cambios que guardar.".into());
            cx.notify();
            return;
        }
        let request = SaveRequest {
            base: self.draft.base().clone(),
            draft: self.draft.config().clone(),
            expected: (!self.draft.overwrite)
                .then(|| self.draft.baseline().unwrap_or_default().to_owned()),
        };
        let task = self
            .model
            .update(cx, |model, cx| model.write_settings(request, cx));
        self.saving = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = task.await;
            this.update(cx, |this, cx| this.finish_save(outcome, cx))
                .ok();
        })
        .detach();
    }

    fn finish_save(&mut self, outcome: SaveOutcome, cx: &mut Context<'_, Self>) {
        self.saving = false;
        match outcome {
            SaveOutcome::Saved(text) => {
                let config = self.draft.config().clone();
                self.model
                    .update(cx, |model, cx| model.adopt_saved(config, text.clone(), cx));
                self.draft.commit_saved(text);
            }
            SaveOutcome::Conflict { text, config } => {
                self.draft
                    .save_conflicted(text, config.map(|config| *config));
            }
            SaveOutcome::Failed(message) => self.draft.errors = vec![message],
        }
        cx.notify();
    }

    fn on_external_change(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (text, config) = {
            let model = self.model.read(cx);
            (model.disk_text.clone(), model.disk_config.clone())
        };
        if self.draft.external_change(text.as_deref(), config) == ExternalOutcome::Reloaded {
            self.sync_controls(window, cx);
            self.model
                .update(cx, |model, cx| model.set_preview(None, cx));
        }
        cx.notify();
    }

    fn render_rail(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(metrics.settings_rail_width())
            .gap(metrics.spacing_xxs())
            .p(metrics.spacing_sm())
            .border_r_1()
            .border_color(ui.border.opacity(0.6))
            .children(SettingsSection::ALL.into_iter().map(|section| {
                let selected = section == self.section;
                div()
                    .id(SharedString::from(format!("settings-section-{section:?}")))
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .h(ControlSize::Sm.height(metrics))
                    .px(metrics.spacing_sm())
                    .rounded(metrics.radius_md())
                    .cursor_pointer()
                    .text_size(metrics.text_md())
                    .text_color(if selected { ui.text } else { ui.muted })
                    .when(selected, |this| this.bg(ui.accent_soft))
                    .when(!selected, |this| {
                        this.hover(|this| this.bg(ui.surface_hover).text_color(ui.text))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.select_section(section, cx)))
                    .child(
                        axf_ui::components::Icon::new(section_icon(section))
                            .size(axf_ui::components::IconSize::Sm)
                            .color(if selected { ui.accent } else { ui.muted }),
                    )
                    .child(section.label())
            }))
            .into_any_element()
    }

    fn render_header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_lg())
            .py(metrics.spacing_sm())
            .border_b_1()
            .border_color(ui.border.opacity(0.6))
            .child(
                div()
                    .text_size(metrics.font_size)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Ajustes"),
            )
            .when(self.draft.is_dirty(), |this| {
                this.child(Pill::new("Sin guardar", Tone::Warning))
            })
            .child(div().flex_1())
            .child(
                IconButton::new("settings-close", icons::CLOSE)
                    .size(ControlSize::Xs)
                    .tooltip("Cerrar (Esc)")
                    .aria_label("Cerrar ajustes")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss))),
            )
            .into_any_element()
    }

    fn render_section(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        match self.section {
            SettingsSection::Appearance => self.render_appearance(window, cx),
            SettingsSection::Terminal => self.render_terminal(cx),
            SettingsSection::Profiles => self.render_profiles(cx),
            SettingsSection::Shortcuts => self.render_shortcuts(cx),
            SettingsSection::Agents => self.render_agents(cx),
            SettingsSection::Files => self.render_files(cx),
            SettingsSection::Containers => self.render_containers(cx),
            SettingsSection::Ports => self.render_ports(cx),
            SettingsSection::Git => self.render_git(cx),
        }
    }
}

fn section_icon(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::Appearance => icons::PALETTE,
        SettingsSection::Terminal => icons::TERMINAL_PROMPT,
        SettingsSection::Profiles => icons::TERMINAL,
        SettingsSection::Shortcuts => icons::KEYBOARD,
        SettingsSection::Agents => icons::ROBOT,
        SettingsSection::Files => icons::FILE_TREE,
        SettingsSection::Containers => icons::CONTAINER,
        SettingsSection::Ports => icons::PLUG_CONNECTED,
        SettingsSection::Git => icons::GIT_BRANCH,
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let viewport = window.viewport_size();
        let header = self.render_header(cx);
        let rail = self.render_rail(cx);
        let body = self.render_section(window, cx);
        let footer = self.render_footer(cx);
        let wizard = self.ssh_wizard.as_ref().map(|(wizard, _)| wizard.clone());
        div()
            .key_context(SETTINGS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &nav::NextSection, _, cx| {
                this.select_section(this.section.next(1), cx);
            }))
            .on_action(cx.listener(|this, _: &nav::PreviousSection, _, cx| {
                this.select_section(this.section.next(-1), cx);
            }))
            .flex()
            .flex_col()
            .w(metrics.settings_width(viewport.width))
            .h(metrics.settings_height(viewport.height))
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(header)
            .child(
                div().flex().flex_1().min_h_0().child(rail).child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .px(metrics.spacing_xl())
                        .py(metrics.spacing_lg())
                        .child(body),
                ),
            )
            .child(footer)
            .when_some(wizard, |this, wizard| {
                // El asistente tapa el panel: sus atajos (Esc, Enter) mandan.
                this.relative().child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(ui.background.opacity(0.6))
                        .occlude()
                        .child(wizard),
                )
            })
    }
}
