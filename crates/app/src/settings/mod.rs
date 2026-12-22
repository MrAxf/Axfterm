//! Panel de ajustes: overlay que edita un borrador de `config.toml` con
//! vista previa en vivo, guarda con `Ctrl+S` conservando comentarios y avisa
//! si el archivo cambia por fuera.
//!
//! El estado puro vive en [`draft`] y la lista de ajustes en [`catalog`]:
//! de esa tabla salen las filas, la búsqueda y los cambios pendientes. Las
//! secciones con algo más que filas tienen su módulo.

mod agents;
mod appearance;
mod capture;
mod catalog;
mod changes_card;
mod chips;
mod controls;
pub(crate) mod draft;
mod fields;
mod files;
mod footer;
mod frame;
mod items;
mod profile_editor;
mod profiles;
mod rows;
mod rule_editor;
mod search;
mod shortcuts;
#[cfg(feature = "studio")]
pub(crate) mod studio;
mod terminal;

use std::collections::HashMap;
use std::time::Duration;

use axf_config::ProfileId;
use axf_ui::components::SurfaceExt as _;
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::component::select::{SearchableVec, SelectState};
use axf_ui::gpui::component::slider::SliderState;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollAnchor, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, point,
    px,
};
use axf_ui::theme;

use crate::actions::{SETTINGS_CONTEXT, settings as nav};
use crate::model::{AppModel, ModelEvent, SaveOutcome, SaveRequest};
use draft::changes::{ListKind, Target, Undo};
use draft::{BindingError, ExternalOutcome, SettingsDraft, SettingsSection};

/// Lo que dura el destello de la fila a la que se salta.
const FLASH: Duration = Duration::from_millis(1600);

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

/// Formulario abierto en su tarjeta.
enum Editor {
    Profile(profile_editor::ProfileEditor),
    Rule(rule_editor::RuleEditor),
}

impl Editor {
    /// `true` si edita ese elemento (`None`: uno nuevo).
    fn is(&self, kind: ListKind, id: Option<&str>) -> bool {
        match self {
            Self::Profile(editor) => {
                kind == ListKind::Profiles && editor.original.as_ref().map(ProfileId::as_str) == id
            }
            Self::Rule(editor) => kind == ListKind::Rules && editor.original.as_deref() == id,
        }
    }
}

/// Fila a la que se acaba de saltar.
struct Flash {
    target: Target,
    /// Distingue saltos seguidos a la misma fila: reinicia la animación.
    serial: usize,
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
    /// Búsqueda global y resultado elegido.
    query: Entity<InputState>,
    hit: usize,
    editor: Option<Editor>,
    /// Foco de cada tarjeta de perfil o regla, para moverla con Alt+↑/↓.
    item_focus: HashMap<String, FocusHandle>,
    item_drop: Option<items::ItemDrop>,
    /// Asistente de perfil SSH abierto sobre el panel.
    ssh_wizard: Option<(Entity<crate::ssh_wizard::SshWizard>, Subscription)>,
    shortcut_query: Entity<InputState>,
    shortcut_filter: shortcuts::ShortcutFilter,
    capture: Option<capture::Capture>,
    /// Por qué no vale la última combinación capturada.
    clash: Option<BindingError>,
    exclude_input: Entity<InputState>,
    builtin_open: bool,
    confirm: Option<Confirm>,
    changes_open: bool,
    scroll: ScrollHandle,
    anchor: ScrollAnchor,
    flash: Option<Flash>,
    flashes: usize,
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
        let sliders = controls::sliders(&draft, cx, &mut subscriptions);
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
        subscriptions.push(controls::on_font(&ui_font, cx, SettingsDraft::set_ui_font));
        subscriptions.push(controls::on_font(
            &term_font,
            cx,
            SettingsDraft::set_terminal_font,
        ));
        let mut input = |placeholder: &'static str, cx: &mut Context<'_, Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let query = input("Buscar en los ajustes", cx);
        let shortcut_query = input("Filtrar por acción o tecla", cx);
        let exclude_input = input("*.tmp", cx);
        subscriptions.push(cx.subscribe(&query, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.hit = 0;
            }
            cx.notify();
        }));
        subscriptions.push(cx.subscribe(&shortcut_query, |_, _, _: &InputEvent, cx| cx.notify()));
        subscriptions.push(cx.subscribe_in(
            &exclude_input,
            window,
            |this, input, event, window, cx| {
                if chips::commits(event, input, cx) {
                    this.commit_exclude(window, cx);
                }
                cx.notify();
            },
        ));
        subscriptions.push(
            cx.subscribe_in(&model, window, |this, _, event, window, cx| {
                if *event == ModelEvent::ConfigFileChanged {
                    this.on_external_change(window, cx);
                }
            }),
        );
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let scroll = ScrollHandle::new();
        Self {
            model,
            draft,
            section: SettingsSection::default(),
            focus,
            saving: false,
            sliders,
            ui_font,
            term_font,
            query,
            hit: 0,
            editor: None,
            item_focus: HashMap::new(),
            item_drop: None,
            ssh_wizard: None,
            shortcut_query,
            shortcut_filter: shortcuts::ShortcutFilter::default(),
            capture: None,
            clash: None,
            exclude_input,
            builtin_open: false,
            confirm: None,
            changes_open: false,
            anchor: ScrollAnchor::for_handle(scroll.clone()),
            scroll,
            flash: None,
            flashes: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Aplica el borrador como vista previa de la apariencia.
    fn preview(&mut self, cx: &mut Context<'_, Self>) {
        let config = self.draft.config().clone();
        self.model
            .update(cx, |model, cx| model.set_preview(Some(config), cx));
    }

    /// Lleva sliders y selectores al valor del borrador (tras recargar,
    /// deshacer o restaurar valores por defecto).
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let config = self.draft.config().clone();
        controls::sync_sliders(&self.sliders, &config, window, cx);
        controls::sync_font(&self.ui_font, config.ui.font_family.as_deref(), window, cx);
        controls::sync_font(
            &self.term_font,
            config.terminal.font_family.as_deref(),
            window,
            cx,
        );
    }

    /// Deshace un cambio pendiente.
    fn undo(&mut self, undo: &Undo, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.draft.undo(undo);
        self.drop_stale_editor(window, cx);
        self.sync_controls(window, cx);
        self.preview(cx);
        if !self.draft.is_dirty() {
            self.changes_open = false;
        }
        cx.notify();
    }

    /// Cierra el editor si lo que editaba ya no existe.
    fn drop_stale_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let gone = match &self.editor {
            Some(Editor::Profile(editor)) => editor
                .original
                .as_ref()
                .is_some_and(|id| self.draft.config().profile(id).is_none()),
            Some(Editor::Rule(editor)) => editor
                .original
                .as_ref()
                .is_some_and(|id| self.draft.rule(id).is_none()),
            None => false,
        };
        if gone {
            self.close_editor(window, cx);
        }
    }

    /// Cierra el editor y devuelve el foco al panel para que Esc y Ctrl+S
    /// sigan llegando.
    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.editor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Enseña el error de una operación en el aviso del pie.
    fn report(&mut self, result: Result<(), String>, cx: &mut Context<'_, Self>) {
        if let Err(message) = result {
            self.draft.errors = vec![message];
        }
        cx.notify();
    }

    /// Abre el panel directamente en `section` (p. ej. desde el aviso de una
    /// sección desactivada del panel derecho).
    pub(crate) fn show_section(&mut self, section: SettingsSection, cx: &mut Context<'_, Self>) {
        self.cancel_capture(cx);
        self.changes_open = false;
        if self.section != section {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.section = section;
        cx.notify();
    }

    /// Cambia de sección desde el raíl o el teclado: cierra la búsqueda.
    fn select_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.clear_query(window, cx);
        self.show_section(section, cx);
    }

    fn searching(&self, cx: &Context<'_, Self>) -> bool {
        !self.query.read(cx).value().trim().is_empty()
    }

    fn clear_query(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.query.read(cx).value().is_empty() {
            self.query
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.hit = 0;
    }

    /// Va a una fila de otra sección, la deja a la vista y la resalta.
    fn go_to(
        &mut self,
        section: SettingsSection,
        target: Option<Target>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.select_section(section, window, cx);
        window.focus(&self.focus, cx);
        let Some(target) = target else {
            return;
        };
        match &target {
            Target::Shortcut(_) => {
                self.shortcut_filter = shortcuts::ShortcutFilter::default();
                self.shortcut_query
                    .update(cx, |state, cx| state.set_value("", window, cx));
            }
            Target::Builtin(_) => self.builtin_open = true,
            Target::Setting(_) | Target::Profile(_) | Target::Rule(_) => {}
        }
        self.highlight(target, window, cx);
    }

    /// Resalta una fila de la sección actual y la trae a la vista.
    fn highlight(&mut self, target: Target, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.flashes += 1;
        let serial = self.flashes;
        self.flash = Some(Flash { target, serial });
        self.anchor = ScrollAnchor::for_handle(self.scroll.clone());
        // La fila se pinta en el próximo frame; solo entonces se sabe dónde
        // está y se puede desplazar hasta ella.
        self.reveal_when_painted(window, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            this.update(cx, |this, cx| {
                if this
                    .flash
                    .as_ref()
                    .is_some_and(|flash| flash.serial == serial)
                {
                    this.flash = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Tras el próximo frame, desplaza la vista hasta la fila anclada.
    fn reveal_when_painted(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |this, window, cx| {
                this.anchor.scroll_to(window, cx);
                cx.on_next_frame(window, |this, _, cx| {
                    // Con aire por encima: se lee también el título del grupo.
                    let lead = theme::metrics(cx).control_height_md() * 2.0;
                    let offset = this.scroll.offset();
                    this.scroll
                        .set_offset(point(offset.x, (offset.y + lead).min(px(0.0))));
                    cx.notify();
                });
                cx.notify();
            });
            cx.notify();
        });
    }

    /// Esc cierra por capas: captura → lista de cambios → editor →
    /// confirmación → error → búsqueda → panel.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.capture.is_some() {
            self.cancel_capture(cx);
        } else if self.changes_open {
            self.changes_open = false;
        } else if self.editor.is_some() {
            self.close_editor(window, cx);
        } else if self.confirm.is_some() {
            self.confirm = None;
        } else if !self.draft.errors.is_empty() {
            self.draft.errors.clear();
        } else if !self.query.read(cx).value().is_empty() {
            self.clear_query(window, cx);
            window.focus(&self.focus, cx);
        } else {
            cx.emit(SettingsEvent::Dismiss);
        }
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.saving || self.capture.is_some() {
            return;
        }
        if let Some(editor) = &self.editor {
            let what = match editor {
                Editor::Profile(_) => "el perfil",
                Editor::Rule(_) => "la regla",
            };
            self.draft.errors = vec![format!(
                "Aplica o cancela {what} en edición antes de guardar."
            )];
            cx.notify();
            return;
        }
        self.commit_exclude(window, cx);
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
        self.changes_open = false;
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
            self.after_reload(window, cx);
        }
        cx.notify();
    }

    /// El borrador acaba de adoptar el archivo: controles y vista previa.
    fn after_reload(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.drop_stale_editor(window, cx);
        self.sync_controls(window, cx);
        self.model
            .update(cx, |model, cx| model.set_preview(None, cx));
    }

    fn render_section(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let body = match self.section {
            SettingsSection::Appearance => self.render_appearance(window, cx),
            SettingsSection::Terminal => self.render_terminal(window, cx),
            SettingsSection::Profiles => self.render_profiles(window, cx),
            SettingsSection::Shortcuts => self.render_shortcuts(window, cx),
            SettingsSection::Agents => self.render_agents(window, cx),
            SettingsSection::Files => self.render_files(window, cx),
            // Solo filas de la tabla.
            SettingsSection::Containers | SettingsSection::Ports | SettingsSection::Git => {
                self.render_groups(self.section, window, cx)
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .child(self.render_title(cx))
            .children(body)
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let viewport = window.viewport_size();
        let changes = self.draft.changes();
        let header = self.render_header(window, cx);
        let rail = self.render_rail(&changes, cx);
        let body = if self.searching(cx) {
            self.render_search(cx)
        } else {
            self.render_section(window, cx)
        };
        let banner = self.render_banner(cx);
        let footer = self.render_footer(changes.len(), cx);
        let card = (self.changes_open && !changes.is_empty())
            .then(|| self.render_changes_card(&changes, cx));
        let wizard = self.ssh_wizard.as_ref().map(|(wizard, _)| wizard.clone());
        div()
            .key_context(SETTINGS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &nav::Search, window, cx| {
                this.query.update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &nav::NextSection, window, cx| {
                this.select_section(this.section.next(1), window, cx);
            }))
            .on_action(cx.listener(|this, _: &nav::PreviousSection, window, cx| {
                this.select_section(this.section.next(-1), window, cx);
            }))
            .relative()
            .flex()
            .flex_col()
            .w(metrics.settings_width(viewport.width))
            .h(metrics.settings_height(viewport.height))
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .text_size(metrics.text_md())
            .child(header)
            .child(
                div().flex().flex_1().min_h_0().child(rail).child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .pl(metrics.spacing_sm())
                        .pr(metrics.spacing_lg())
                        // Aire para los halos, que el scroll recorta.
                        .pt(metrics.spacing_xs())
                        .pb(metrics.spacing_lg())
                        .child(body),
                ),
            )
            .children(banner)
            .child(footer)
            .children(card)
            .when_some(wizard, |this, wizard| {
                // El asistente tapa el panel: sus atajos (Esc, Enter) mandan.
                this.child(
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
