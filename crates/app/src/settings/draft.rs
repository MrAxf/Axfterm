//! Borrador del panel de ajustes: copia editable de la config, validación,
//! reglas de perfiles y atajos, y decisión ante cambios externos.
//!
//! Nada aquí toca disco ni GPUI: la vista llama a estos métodos y el modelo
//! escribe con `axf_config::write_config_checked` en segundo plano.

use std::ops::RangeInclusive;

use axf_config::{Config, CursorStyle, KeyChords, Profile, ProfileId, ranges};

use crate::actions;
use crate::keymap::{self, Keymap};

pub(crate) mod changes;
mod files;
pub(crate) mod form;

use changes::ListKind;
use form::{FormError, ProfileForm};

/// Paso de los sliders de escala e interlineado.
pub(crate) const FINE_STEP: f32 = 0.05;
/// Paso del historial de terminal.
pub(crate) const SCROLLBACK_STEP: u32 = 1000;
/// Paso de la memoria de imágenes en línea, en MiB.
pub(crate) const IMAGE_MEMORY_STEP: u32 = 16;
/// Paso del intervalo de escaneo de agentes.
pub(crate) const SCAN_STEP: u64 = 100;

/// Sección del panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    /// Tema, fuente y escala de la UI.
    #[default]
    Appearance,
    /// Fuente, historial, cursor y perfil predeterminado.
    Terminal,
    /// Perfiles de terminal.
    Profiles,
    /// Atajos de teclado.
    Shortcuts,
    /// Detección de agentes.
    Agents,
    /// Explorador de archivos y reglas de apertura.
    Files,
    /// Contenedores del panel derecho.
    Containers,
    /// Puertos en escucha del panel derecho.
    Ports,
    /// Git del panel derecho, explorador y sidebar.
    Git,
}

impl SettingsSection {
    /// Todas, en el orden del raíl.
    pub(crate) const ALL: [Self; 9] = [
        Self::Appearance,
        Self::Terminal,
        Self::Profiles,
        Self::Shortcuts,
        Self::Agents,
        Self::Files,
        Self::Containers,
        Self::Ports,
        Self::Git,
    ];

    /// Título visible.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Apariencia",
            Self::Terminal => "Terminal",
            Self::Profiles => "Perfiles",
            Self::Shortcuts => "Atajos",
            Self::Agents => "Agentes",
            Self::Files => "Archivos",
            Self::Containers => "Contenedores",
            Self::Ports => "Puertos",
            Self::Git => "Git",
        }
    }

    /// Posición en el raíl.
    pub(crate) fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or(0)
    }

    /// Sección vecina, cíclica.
    pub(crate) fn next(self, delta: isize) -> Self {
        let len = Self::ALL.len() as isize;
        let index = self.index() as isize;
        Self::ALL[(index + delta).rem_euclid(len) as usize]
    }
}

/// Por qué no se puede asignar un atajo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindingError {
    pub(crate) message: String,
    /// Atajo pedido, si es válido y solo choca con otra acción: se puede
    /// quitar a su dueña con [`SettingsDraft::reassign`].
    pub(crate) taken: Option<String>,
}

/// Archivo cambiado por fuera mientras el borrador tenía cambios.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Conflict {
    /// Texto actual del archivo.
    pub(crate) text: Option<String>,
    /// Config que contiene.
    pub(crate) config: Config,
}

/// Qué pasó con un cambio externo de `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExternalOutcome {
    /// Es la propia escritura del panel.
    Ignored,
    /// El borrador estaba limpio y adopta el archivo.
    Reloaded,
    /// El borrador tiene cambios: el usuario decide.
    Conflict,
    /// El archivo no es válido: se conserva el borrador.
    Invalid,
}

/// Estado editable del panel.
#[derive(Clone, Debug)]
pub(crate) struct SettingsDraft {
    /// Config del archivo al abrir o tras guardar.
    base: Config,
    /// Config editada.
    draft: Config,
    /// Texto del archivo correspondiente a `base` (`None` si no existe).
    baseline: Option<String>,
    /// Errores de validación del último intento de guardar.
    pub(crate) errors: Vec<String>,
    /// Aviso informativo (guardado, recargado…).
    pub(crate) notice: Option<String>,
    /// Cambio externo pendiente de decisión.
    pub(crate) conflict: Option<Conflict>,
    /// El usuario aceptó sobrescribir un archivo cambiado por fuera.
    pub(crate) overwrite: bool,
}

impl SettingsDraft {
    /// Borrador sobre la config del archivo y su texto.
    pub(crate) fn new(base: Config, baseline: Option<String>) -> Self {
        Self {
            draft: base.clone(),
            base,
            baseline,
            errors: Vec::new(),
            notice: None,
            conflict: None,
            overwrite: false,
        }
    }

    /// Config editada.
    pub(crate) fn config(&self) -> &Config {
        &self.draft
    }

    /// Config del archivo.
    pub(crate) fn base(&self) -> &Config {
        &self.base
    }

    /// Texto del archivo que se espera encontrar al guardar.
    pub(crate) fn baseline(&self) -> Option<&str> {
        self.baseline.as_deref()
    }

    /// `true` si hay cambios sin guardar.
    pub(crate) fn is_dirty(&self) -> bool {
        self.draft != self.base
    }

    /// Aplica un cambio y limpia los mensajes del intento anterior.
    fn edit(&mut self, change: impl FnOnce(&mut Config)) {
        change(&mut self.draft);
        self.errors.clear();
        self.notice = None;
    }

    // --- Apariencia y terminal -------------------------------------------

    pub(crate) fn set_theme(&mut self, name: &str) {
        self.edit(|config| config.ui.theme = name.to_owned());
    }

    pub(crate) fn set_ui_font(&mut self, family: Option<String>) {
        self.edit(|config| config.ui.font_family = family);
    }

    pub(crate) fn set_ui_font_size(&mut self, value: f32) {
        self.edit(|config| config.ui.font_size = snap(value, ranges::UI_FONT_SIZE, 1.0));
    }

    pub(crate) fn set_ui_scale(&mut self, value: f32) {
        self.edit(|config| config.ui.scale = snap(value, ranges::UI_SCALE, FINE_STEP));
    }

    pub(crate) fn set_terminal_font(&mut self, family: Option<String>) {
        self.edit(|config| config.terminal.font_family = family);
    }

    pub(crate) fn set_terminal_font_size(&mut self, value: f32) {
        self.edit(|config| {
            config.terminal.font_size = snap(value, ranges::TERMINAL_FONT_SIZE, 1.0);
        });
    }

    pub(crate) fn set_line_height(&mut self, value: f32) {
        self.edit(|config| {
            config.terminal.line_height = snap(value, ranges::TERMINAL_LINE_HEIGHT, FINE_STEP);
        });
    }

    pub(crate) fn set_scrollback(&mut self, value: f32) {
        let max = axf_config::MAX_SCROLLBACK_LINES;
        let steps = (value.max(0.0) / SCROLLBACK_STEP as f32).round() as u32;
        self.edit(|config| {
            config.terminal.scrollback_lines = steps.saturating_mul(SCROLLBACK_STEP).min(max);
        });
    }

    pub(crate) fn set_font_ligatures(&mut self, enabled: bool) {
        self.edit(|config| config.terminal.font_ligatures = enabled);
    }

    pub(crate) fn set_cursor_style(&mut self, style: CursorStyle) {
        self.edit(|config| config.terminal.cursor_style = style);
    }

    pub(crate) fn set_cursor_blink(&mut self, blink: bool) {
        self.edit(|config| config.terminal.cursor_blink = blink);
    }

    pub(crate) fn set_inline_images(&mut self, enabled: bool) {
        self.edit(|config| config.terminal.inline_images = enabled);
    }

    pub(crate) fn set_link_paths(&mut self, enabled: bool) {
        self.edit(|config| config.terminal.link_paths = enabled);
    }

    pub(crate) fn set_link_require_ctrl(&mut self, required: bool) {
        self.edit(|config| config.terminal.link_require_ctrl = required);
    }

    pub(crate) fn set_image_memory(&mut self, value: f32) {
        let range = ranges::IMAGE_MEMORY_MB;
        let steps = (value.max(0.0) / IMAGE_MEMORY_STEP as f32).round() as u32;
        let value = steps
            .saturating_mul(IMAGE_MEMORY_STEP)
            .clamp(*range.start(), *range.end());
        self.edit(|config| config.terminal.image_memory_mb = value);
    }

    pub(crate) fn set_default_profile(&mut self, id: &ProfileId) {
        if self.draft.profile(id).is_some() {
            self.edit(|config| config.terminal.default_profile = id.clone());
        }
    }

    // --- Agentes ---------------------------------------------------------

    pub(crate) fn set_agents_enabled(&mut self, enabled: bool) {
        self.edit(|config| config.agents.enabled = enabled);
    }

    pub(crate) fn set_containers_enabled(&mut self, enabled: bool) {
        self.edit(|config| config.containers.enabled = enabled);
    }

    pub(crate) fn set_containers_show_stopped(&mut self, show: bool) {
        self.edit(|config| config.containers.show_stopped = show);
    }

    pub(crate) fn set_ports_enabled(&mut self, enabled: bool) {
        self.edit(|config| config.ports.enabled = enabled);
    }

    pub(crate) fn set_ports_show_system(&mut self, show: bool) {
        self.edit(|config| config.ports.show_system = show);
    }

    pub(crate) fn set_git_enabled(&mut self, enabled: bool) {
        self.edit(|config| config.git.enabled = enabled);
    }

    pub(crate) fn set_git_explorer_decorations(&mut self, enabled: bool) {
        self.edit(|config| config.git.explorer_decorations = enabled);
    }

    pub(crate) fn set_git_sidebar_branch(&mut self, enabled: bool) {
        self.edit(|config| config.git.sidebar_branch = enabled);
    }

    pub(crate) fn set_git_conventional_commits(&mut self, enabled: bool) {
        self.edit(|config| config.git.conventional_commits = enabled);
    }

    pub(crate) fn set_show_quota(&mut self, show: bool) {
        self.edit(|config| config.agents.show_quota = show);
    }

    pub(crate) fn set_fullscreen_tui(&mut self, fullscreen: bool) {
        self.edit(|config| config.agents.fullscreen_tui = fullscreen);
    }

    pub(crate) fn set_notify_on_attention(&mut self, notify: bool) {
        self.edit(|config| config.agents.notify_on_attention = notify);
    }

    pub(crate) fn set_scan_interval(&mut self, value: f32) {
        let range = ranges::SCAN_INTERVAL_MS;
        let steps = (value.max(0.0) / SCAN_STEP as f32).round() as u64;
        let value = (steps * SCAN_STEP).clamp(*range.start(), *range.end());
        self.edit(|config| config.agents.scan_interval_ms = value);
    }

    // --- Perfiles --------------------------------------------------------

    /// Crea (`original = None`) o actualiza un perfil. Devuelve su id.
    pub(crate) fn save_profile(
        &mut self,
        original: Option<&ProfileId>,
        form: &ProfileForm,
    ) -> Result<ProfileId, FormError> {
        form.check()?;
        let mut candidate = self.draft.clone();
        let icon = form
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|icon| !icon.is_empty())
            .map(str::to_owned);
        let id = match original {
            Some(id) => {
                let profile = candidate
                    .profiles
                    .iter_mut()
                    .find(|profile| &profile.id == id)
                    .ok_or_else(|| format!("El perfil «{id}» ya no existe."))?;
                profile.name = form.name.trim().to_owned();
                profile.command = form.command.trim().to_owned();
                profile.icon = icon;
                id.clone()
            }
            None => {
                let id = unique_id(&candidate, &slugify(&form.name));
                let mut profile = Profile::new(id.clone(), form.name.trim(), form.command.trim());
                profile.icon = icon;
                candidate.profiles.push(profile);
                id
            }
        };
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(id)
    }

    /// Copia un perfil justo debajo del original.
    pub(crate) fn duplicate_profile(&mut self, id: &ProfileId) -> Result<ProfileId, String> {
        let index = self.profile_index(id)?;
        let mut copy = self.draft.profiles[index].clone();
        copy.name = format!("{} (copia)", copy.name);
        copy.id = unique_id(&self.draft, &slugify(&copy.name));
        let mut candidate = self.draft.clone();
        candidate.profiles.insert(index + 1, copy.clone());
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(copy.id)
    }

    /// Añade un perfil (del asistente SSH) o sustituye al que tiene su id.
    pub(crate) fn upsert_profile(&mut self, profile: Profile) -> Result<ProfileId, String> {
        let id = profile.id.clone();
        let mut candidate = self.draft.clone();
        candidate.upsert_profile(profile);
        candidate.validate().map_err(|error| error.to_string())?;
        self.edit(|config| *config = candidate);
        Ok(id)
    }

    /// Borra un perfil. No se puede borrar el último ni el predeterminado.
    pub(crate) fn delete_profile(&mut self, id: &ProfileId) -> Result<(), String> {
        let index = self.profile_index(id)?;
        if self.draft.profiles.len() == 1 {
            return Err("Debe quedar al menos un perfil.".into());
        }
        if &self.draft.terminal.default_profile == id {
            return Err("Elige otro perfil predeterminado antes de borrar este.".into());
        }
        self.edit(|config| {
            config.profiles.remove(index);
        });
        Ok(())
    }

    /// Lleva un perfil o una regla a la posición `target` de su lista.
    pub(crate) fn move_item(&mut self, kind: ListKind, id: &str, target: usize) {
        fn shift<T>(list: &mut Vec<T>, from: Option<usize>, to: usize) {
            if let Some(from) = from.filter(|_| to < list.len()) {
                let item = list.remove(from);
                list.insert(to, item);
            }
        }
        self.edit(|config| match kind {
            ListKind::Profiles => {
                let from = config.profiles.iter().position(|p| p.id.as_str() == id);
                shift(&mut config.profiles, from, target);
            }
            ListKind::Rules => {
                let from = config.files.rules.iter().position(|rule| rule.id == id);
                shift(&mut config.files.rules, from, target);
            }
        });
    }

    fn profile_index(&self, id: &ProfileId) -> Result<usize, String> {
        self.draft
            .profiles
            .iter()
            .position(|profile| &profile.id == id)
            .ok_or_else(|| format!("El perfil «{id}» ya no existe."))
    }

    // --- Atajos ----------------------------------------------------------

    /// Keymap resuelto del borrador.
    pub(crate) fn keymap(&self) -> Keymap {
        Keymap::resolve(&self.draft.keymap)
    }

    /// `true` si la acción tiene atajos distintos de los de fábrica.
    pub(crate) fn is_custom_binding(&self, id: &str) -> bool {
        self.draft.keymap.bindings.contains_key(id)
            || self.draft.keymap.unbind.iter().any(|entry| entry == id)
    }

    /// Asigna un único atajo a una acción.
    pub(crate) fn set_binding(&mut self, id: &str, chord: &str) -> Result<(), BindingError> {
        let chord = chord.trim().to_ascii_lowercase();
        keymap::validate_chord(&chord).map_err(|reason| BindingError {
            message: format!("«{}» {reason}.", keymap::format_chord(&chord)),
            taken: None,
        })?;
        if let Some(owner) = self.keymap().owner_of(&chord)
            && owner.id != id
        {
            return Err(BindingError {
                message: format!(
                    "«{}» ya está asignado a «{}».",
                    keymap::format_chord(&chord),
                    owner.label
                ),
                taken: Some(chord),
            });
        }
        self.edit(|config| {
            let keymap = &mut config.keymap;
            keymap
                .unbind
                .retain(|entry| entry != id && !entry.eq_ignore_ascii_case(&chord));
            let is_default = actions::find(id).is_some_and(|spec| spec.keys == [chord.as_str()]);
            if is_default {
                keymap.bindings.remove(id);
            } else {
                keymap
                    .bindings
                    .insert(id.to_owned(), KeyChords(vec![chord.clone()]));
            }
        });
        Ok(())
    }

    /// Como [`Self::set_binding`], pero quita antes el atajo a la acción que
    /// lo tenga; esta conserva los demás que tuviera.
    pub(crate) fn reassign(&mut self, id: &str, chord: &str) -> Result<(), BindingError> {
        let chord = chord.trim().to_ascii_lowercase();
        let keymap = self.keymap();
        if let Some(owner) = keymap.owner_of(&chord).filter(|owner| owner.id != id) {
            let rest: Vec<String> = keymap
                .chords_for(owner.id)
                .into_iter()
                .filter(|other| *other != chord)
                .map(str::to_owned)
                .collect();
            if rest.is_empty() {
                self.unbind_action(owner.id);
            } else {
                self.edit(|config| {
                    config
                        .keymap
                        .bindings
                        .insert(owner.id.to_owned(), KeyChords(rest));
                });
            }
        }
        self.set_binding(id, &chord)
    }

    /// Deja una acción sin atajo.
    pub(crate) fn unbind_action(&mut self, id: &str) {
        self.edit(|config| {
            let keymap = &mut config.keymap;
            keymap.bindings.remove(id);
            if !keymap.unbind.iter().any(|entry| entry == id) {
                keymap.unbind.push(id.to_owned());
            }
        });
    }

    /// Vuelve a los atajos de fábrica de una acción.
    pub(crate) fn reset_action(&mut self, id: &str) {
        self.edit(|config| {
            config.keymap.bindings.remove(id);
            config.keymap.unbind.retain(|entry| entry != id);
        });
    }

    // --- Validación y guardado -------------------------------------------

    /// Valida el borrador entero. Guarda los errores para mostrarlos.
    pub(crate) fn validate(&mut self) -> bool {
        let mut errors = Vec::new();
        if let Err(error) = self.draft.validate() {
            errors.push(error.to_string());
        }
        errors.extend(self.keymap().errors);
        self.errors = errors;
        self.errors.is_empty()
    }

    /// Restaura los valores por defecto conservando perfiles, perfil
    /// predeterminado y agentes personalizados (no se editan aquí).
    pub(crate) fn restore_defaults(&mut self) {
        let profiles = self.draft.profiles.clone();
        let default_profile = self.draft.terminal.default_profile.clone();
        let custom = self.draft.agents.custom.clone();
        self.edit(|config| {
            *config = Config::with_profiles(profiles, Some(default_profile));
            config.agents.custom = custom;
        });
    }

    /// Tras escribir el archivo: el borrador pasa a ser la base.
    pub(crate) fn commit_saved(&mut self, written: String) {
        self.base = self.draft.clone();
        self.baseline = Some(written);
        self.errors.clear();
        self.conflict = None;
        self.overwrite = false;
        self.notice = Some("Configuración guardada.".into());
    }

    /// El archivo cambió por fuera: `text` es su contenido y `parsed` su
    /// config si es válida.
    pub(crate) fn external_change(
        &mut self,
        text: Option<&str>,
        parsed: Option<Config>,
    ) -> ExternalOutcome {
        if text == self.baseline.as_deref() {
            return ExternalOutcome::Ignored;
        }
        let Some(config) = parsed else {
            self.notice =
                Some("config.toml cambió pero no es válido; se conserva el borrador.".into());
            return ExternalOutcome::Invalid;
        };
        if self.is_dirty() {
            self.overwrite = false;
            self.conflict = Some(Conflict {
                text: text.map(str::to_owned),
                config,
            });
            return ExternalOutcome::Conflict;
        }
        self.adopt(text.map(str::to_owned), config);
        self.notice = Some("config.toml cambió fuera del panel; se recargó.".into());
        ExternalOutcome::Reloaded
    }

    /// Descarta el borrador y adopta el archivo en conflicto.
    pub(crate) fn reload_external(&mut self) {
        if let Some(conflict) = self.conflict.take() {
            self.adopt(conflict.text, conflict.config);
            self.notice = Some("Se cargó la versión del archivo.".into());
        }
    }

    /// Oculta el conflicto y sigue editando; guardar volverá a preguntar.
    pub(crate) fn keep_editing(&mut self) {
        self.conflict = None;
    }

    /// Acepta sobrescribir el archivo cambiado por fuera.
    pub(crate) fn allow_overwrite(&mut self) {
        self.conflict = None;
        self.overwrite = true;
    }

    /// El guardado chocó con un archivo distinto del esperado.
    pub(crate) fn save_conflicted(&mut self, text: Option<String>, parsed: Option<Config>) {
        self.overwrite = false;
        match parsed {
            Some(config) => self.conflict = Some(Conflict { text, config }),
            None => {
                self.errors = vec![
                    "config.toml cambió fuera del panel y no es válido; corrígelo o \
                     sobrescríbelo."
                        .into(),
                ];
            }
        }
    }

    fn adopt(&mut self, text: Option<String>, config: Config) {
        self.base = config.clone();
        self.draft = config;
        self.baseline = text;
        self.errors.clear();
        self.overwrite = false;
    }
}

/// Recorta al rango y redondea al paso, sin ruido de coma flotante.
pub(crate) fn snap(value: f32, range: RangeInclusive<f32>, step: f32) -> f32 {
    let (min, max) = (*range.start(), *range.end());
    let steps = ((value.clamp(min, max) - min) / step).round();
    let snapped = min + steps * step;
    ((snapped * 1000.0).round() / 1000.0).clamp(min, max)
}

/// `Git Bash (MSYS)` → `git-bash-msys`.
pub(crate) fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() {
        "perfil".into()
    } else {
        slug
    }
}

/// `base`, o `base-2`, `base-3`… si ya existe.
fn unique_id(config: &Config, base: &str) -> ProfileId {
    let taken = |candidate: &str| {
        config
            .profiles
            .iter()
            .any(|profile| profile.id.as_str() == candidate)
    };
    if !taken(base) {
        return ProfileId::new(base);
    }
    let mut index = 2;
    loop {
        let candidate = format!("{base}-{index}");
        if !taken(&candidate) {
            return ProfileId::new(candidate);
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests;
