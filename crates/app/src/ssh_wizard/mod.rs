//! Asistente «Nuevo perfil SSH», en un modal de cuatro pasos: origen (a mano
//! o un `Host` de `~/.ssh/config`) → conexión (host, usuario y puerto) →
//! identidad (clave privada y nombre) → resumen.
//!
//! Teclado: ↑/↓ eligen en la lista de origen, Tab/Shift+Tab pasan de campo,
//! Enter valida el paso y avanza, Esc retrocede (en el primer paso cierra) y
//! Ctrl+Enter guarda desde cualquier paso si todo es válido. El asistente no escribe nada: emite
//! [`SshWizardEvent::Save`] con el perfil y quien lo abrió decide dónde va
//! (`config.toml` directamente o el borrador de Ajustes). Solo se guarda la
//! ruta de la clave; la passphrase se pide al conectar.

mod render;
mod steps;

use axf_config::{Config, Profile};
use axf_ui::gpui::component::input::InputState;
use axf_ui::gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions,
    ScrollHandle, Window,
};

use steps::{Field, Fields, Invalid, Step};

/// Eventos hacia quien abrió el asistente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SshWizardEvent {
    /// Guardar este perfil (nuevo o editado).
    Save(Profile),
    /// Cerrar sin guardar.
    Cancel,
}

/// Hosts de `~/.ssh/config` para el paso de origen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ConfigHosts {
    Loading,
    Ready(Vec<String>),
}

/// Vista del asistente.
pub(crate) struct SshWizard {
    step: Step,
    /// Config de la que salen ids libres y el `ssh` del sistema.
    config: Config,
    /// Perfil que se edita (`None` = nuevo).
    editing: Option<Profile>,
    hosts: ConfigHosts,
    /// Fila elegida en el paso de origen: 0 = a mano, `n` = `hosts[n - 1]`.
    origin_cursor: usize,
    host: Entity<InputState>,
    user: Entity<InputState>,
    port: Entity<InputState>,
    identity: Entity<InputState>,
    name: Entity<InputState>,
    /// Nombre propuesto la última vez (el host): sigue al host mientras el
    /// usuario no lo cambie.
    proposed_name: String,
    /// Campo que no vale en el paso actual (se pinta en rojo con su motivo).
    invalid: Option<Invalid>,
    /// Error al guardar (lo fija quien guarda).
    error: Option<String>,
    /// Guardado en curso (lo fija quien guarda).
    saving: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl std::fmt::Debug for SshWizard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshWizard")
            .field("step", &self.step)
            .field("editing", &self.editing.as_ref().map(|profile| &profile.id))
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SshWizardEvent> for SshWizard {}

impl Focusable for SshWizard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SshWizard {
    /// Asistente para un perfil nuevo. Lee `~/.ssh/config` en segundo plano.
    pub(crate) fn new(config: Config, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut wizard = Self::build(config, None, window, cx);
        wizard.load_hosts(cx);
        wizard.go(Step::Origin, window, cx);
        wizard
    }

    /// Asistente para editar `profile`: empieza en el resumen.
    pub(crate) fn edit(
        config: Config,
        profile: Profile,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let fields = Fields::from_profile(&profile);
        let mut wizard = Self::build(config, Some(profile), window, cx);
        wizard.hosts = ConfigHosts::Ready(Vec::new());
        wizard.set_fields(&fields, window, cx);
        wizard.go(Step::Summary, window, cx);
        wizard
    }

    fn build(
        config: Config,
        editing: Option<Profile>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        // Enter y Ctrl+Enter no se escuchan como `PressEnter`: un campo de
        // una línea propaga la tecla y llega como `Advance`/`Confirm`.
        // Atender las dos cosas avanzaba dos pasos.
        let mut input = |field: Field, cx: &mut Context<'_, Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(field.info().placeholder))
        };
        let host = input(Field::Host, cx);
        let user = input(Field::User, cx);
        let port = input(Field::Port, cx);
        let identity = input(Field::Identity, cx);
        let name = input(Field::Name, cx);
        Self {
            step: Step::Origin,
            config,
            editing,
            hosts: ConfigHosts::Loading,
            origin_cursor: 0,
            host,
            user,
            port,
            identity,
            name,
            proposed_name: String::new(),
            invalid: None,
            error: None,
            saving: false,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    fn load_hosts(&mut self, cx: &mut Context<'_, Self>) {
        let ssh = self.config.ssh.clone();
        let task = cx
            .background_executor()
            .spawn(async move { axf_config::ssh_config_hosts(&ssh) });
        cx.spawn(async move |this, cx| {
            let hosts = task.await;
            this.update(cx, |this, cx| {
                // Solo si nadie fijó la lista entretanto (Studio).
                if this.hosts == ConfigHosts::Loading {
                    this.hosts = ConfigHosts::Ready(hosts);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Guardado en curso o terminado con error (lo llama quien guarda).
    pub(crate) fn set_saving(
        &mut self,
        saving: bool,
        error: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.saving = saving;
        self.error = error;
        cx.notify();
    }

    fn fields(&self, cx: &App) -> Fields {
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        Fields {
            host: value(&self.host),
            user: value(&self.user),
            port: value(&self.port),
            identity: value(&self.identity),
            name: value(&self.name),
        }
    }

    fn set_fields(&mut self, fields: &Fields, window: &mut Window, cx: &mut Context<'_, Self>) {
        for (input, value) in [
            (&self.host, &fields.host),
            (&self.user, &fields.user),
            (&self.port, &fields.port),
            (&self.identity, &fields.identity),
            (&self.name, &fields.name),
        ] {
            let value = value.clone();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    fn input_of(&self, field: Field) -> &Entity<InputState> {
        match field {
            Field::Host => &self.host,
            Field::User => &self.user,
            Field::Port => &self.port,
            Field::Identity => &self.identity,
            Field::Name => &self.name,
        }
    }

    /// Primer paso que se muestra: una edición no tiene origen.
    fn first_step(&self) -> Step {
        if self.editing.is_some() {
            Step::Connection
        } else {
            Step::Origin
        }
    }

    /// Enfoca el campo que falla o, si no, el primero del paso.
    pub(crate) fn focus_step(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let field = self
            .invalid
            .as_ref()
            .map(|invalid| invalid.field)
            .filter(|field| field.step() == self.step)
            .or_else(|| self.step.fields().first().copied());
        match field {
            Some(field) => self.focus_field(field, window, cx),
            None => window.focus(&self.focus, cx),
        }
    }

    fn focus_field(&self, field: Field, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.input_of(field).clone().update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Tab/Shift+Tab: siguiente o anterior campo del paso, en círculo.
    fn cycle_field(&mut self, delta: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let fields = self.step.fields();
        if fields.is_empty() {
            return;
        }
        let current = fields.iter().position(|field| {
            self.input_of(*field)
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        });
        let next = match current {
            Some(index) => (index as isize + delta).rem_euclid(fields.len() as isize) as usize,
            None => 0,
        };
        self.focus_field(fields[next], window, cx);
    }

    fn go(&mut self, step: Step, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.step = step;
        self.invalid = None;
        self.error = None;
        if step == Step::Identity {
            // El nombre propuesto es el host: casi siempre basta.
            let current = self.name.read(cx).value().trim().to_owned();
            if current.is_empty() || current == self.proposed_name {
                let host = self.host.read(cx).value().trim().to_owned();
                self.proposed_name.clone_from(&host);
                self.name
                    .update(cx, |input, cx| input.set_value(host, window, cx));
            }
        }
        if step == Step::Origin {
            self.scroll.scroll_to_item(self.origin_cursor);
        }
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Vuelve a un paso ya hecho (píldora o fila del resumen) y enfoca
    /// `field` si se indica.
    fn revisit(
        &mut self,
        step: Step,
        field: Option<Field>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.saving {
            return;
        }
        self.go(step, window, cx);
        if let Some(field) = field {
            self.focus_field(field, window, cx);
        }
    }

    /// Marca `invalid` y lleva el foco a su campo.
    fn show_invalid(&mut self, invalid: Invalid, window: &mut Window, cx: &mut Context<'_, Self>) {
        let step = invalid.field.step();
        if step != self.step {
            self.go(step, window, cx);
        }
        self.invalid = Some(invalid);
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Enter: valida el paso y pasa al siguiente; en el resumen, guarda.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.step {
            Step::Origin => self.apply_origin(window, cx),
            Step::Summary => {
                self.confirm(window, cx);
                return;
            }
            step => {
                if let Err(invalid) = steps::check(step, &self.fields(cx)) {
                    self.show_invalid(invalid, window, cx);
                    return;
                }
            }
        }
        if let Some(next) = self.step.next() {
            self.go(next, window, cx);
        }
    }

    /// Un `Host` de `~/.ssh/config` rellena el destino; «a mano» lo deja.
    fn apply_origin(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let ConfigHosts::Ready(hosts) = &self.hosts else {
            return;
        };
        let Some(alias) = self
            .origin_cursor
            .checked_sub(1)
            .and_then(|index| hosts.get(index))
            .cloned()
        else {
            return;
        };
        self.host
            .update(cx, |input, cx| input.set_value(alias, window, cx));
    }

    /// Esc: paso anterior; en el primero (o en el resumen de una edición
    /// sin pasos previos que mirar), cierra.
    fn back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.saving {
            return;
        }
        let first = self.first_step();
        match self.step.previous().filter(|_| self.step != first) {
            Some(previous) => self.go(previous, window, cx),
            None => cx.emit(SshWizardEvent::Cancel),
        }
    }

    /// Ctrl+Enter o «Guardar»: si algo falla, lleva a ese paso.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.saving {
            return;
        }
        match steps::build_profile(&self.fields(cx), &self.config, self.editing.as_ref()) {
            Ok(profile) => cx.emit(SshWizardEvent::Save(profile)),
            Err(invalid) => self.show_invalid(invalid, window, cx),
        }
    }

    /// ↑/↓ en la lista de origen.
    fn move_choice(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.step != Step::Origin {
            return;
        }
        let len = match &self.hosts {
            ConfigHosts::Ready(hosts) => hosts.len() + 1,
            ConfigHosts::Loading => 1,
        };
        self.origin_cursor =
            (self.origin_cursor as isize + delta).rem_euclid(len as isize) as usize;
        self.scroll.scroll_to_item(self.origin_cursor);
        cx.notify();
    }

    /// «Elegir…»: selector de archivo para la clave privada.
    fn pick_identity(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Elegir clave privada".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                let path = path.display().to_string();
                this.identity
                    .update(cx, |input, cx| input.set_value(path, window, cx));
                this.focus_field(Field::Identity, window, cx);
            })
            .ok();
        })
        .detach();
    }
}

/// Paso en el que Studio deja el asistente.
#[cfg(feature = "studio")]
#[derive(Clone, Copy, Debug)]
pub(crate) enum StudioStep {
    Origin,
    /// Conexión con un host que no vale (para ver el error).
    ConnectionError,
    Identity,
    Summary,
}

#[cfg(feature = "studio")]
impl SshWizard {
    /// Estado de muestra para las capturas: hosts de `~/.ssh/config`
    /// sintéticos y, más allá del origen, campos rellenos.
    pub(crate) fn studio_preset(
        &mut self,
        step: StudioStep,
        hosts: Vec<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.hosts = ConfigHosts::Ready(hosts);
        let fields = Fields {
            host: "build-box".into(),
            user: "ci".into(),
            port: "2222".into(),
            identity: "~/.ssh/id_build".into(),
            name: "Build box".into(),
        };
        match step {
            StudioStep::Origin => {
                self.origin_cursor = 2;
                self.go(Step::Origin, window, cx);
            }
            StudioStep::ConnectionError => {
                self.set_fields(
                    &Fields {
                        host: "ci@build-box".into(),
                        ..fields
                    },
                    window,
                    cx,
                );
                self.go(Step::Connection, window, cx);
                self.advance(window, cx);
            }
            StudioStep::Identity => {
                self.set_fields(&fields, window, cx);
                self.go(Step::Identity, window, cx);
            }
            StudioStep::Summary => {
                self.set_fields(&fields, window, cx);
                self.go(Step::Summary, window, cx);
            }
        }
    }
}
