//! Hot reload de `config.toml` y `themes/`.
//!
//! El watcher avisa por canal; la lectura y el parseo van al executor de
//! fondo. Un error conserva la última config válida y se muestra como aviso.

use axf_config::{Config, ConfigError, WatchEvent};
use axf_ui::gpui::Context;
use axf_ui::theme::{self, ThemeCatalog};

use super::{AppModel, ModelEvent};
use crate::{appearance, keymap::Keymap};

/// Texto de `config.toml` (`None` si no existe) y su config validada.
pub(super) type ConfigRead = (Option<String>, Result<Option<Config>, ConfigError>);

/// Resultado de recargar en segundo plano.
struct Reloaded {
    /// Lectura de `config.toml`, si se pidió.
    config: Option<ConfigRead>,
    themes: Option<ThemeCatalog>,
}

/// Lee `config.toml` y lo valida. Bloqueante: solo en el executor de fondo.
pub(super) fn read_config(path: &std::path::Path) -> ConfigRead {
    match axf_config::read_config_text(path) {
        Ok(Some(text)) => {
            let parsed = axf_config::parse_str(&text, &path.display().to_string()).map(Some);
            (Some(text), parsed)
        }
        Ok(None) => (None, Ok(None)),
        Err(error) => (None, Err(error)),
    }
}

impl AppModel {
    /// Empieza a observar la config y los temas de usuario.
    pub(super) fn watch_config(&mut self, cx: &mut Context<'_, Self>) {
        let watcher = match axf_config::watch(&self.paths.config, &self.paths.themes) {
            Ok(watcher) => watcher,
            Err(error) => {
                self.notify_warning(
                    format!("Los cambios en config.toml no se aplicarán hasta reiniciar: {error}"),
                    cx,
                );
                return;
            }
        };
        let events = watcher.events.clone();
        let config_path = self.paths.config.clone();
        let themes_dir = self.paths.themes.clone();
        cx.spawn(async move |this, cx| {
            // El watcher vive lo que dure esta tarea.
            let _watcher = watcher;
            while let Ok(mut event) = events.recv().await {
                while let Ok(more) = events.try_recv() {
                    event = WatchEvent::merge(event, more);
                }
                let config_path = config_path.clone();
                let themes_dir = themes_dir.clone();
                let reloaded = cx
                    .background_executor()
                    .spawn(async move {
                        Reloaded {
                            config: event.config.then(|| read_config(&config_path)),
                            themes: event
                                .themes
                                .then(|| appearance::catalog(theme::load_dir(&themes_dir))),
                        }
                    })
                    .await;
                if this
                    .update(cx, |model, cx| model.apply_reload(reloaded, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_reload(&mut self, reloaded: Reloaded, cx: &mut Context<'_, Self>) {
        let mut appearance_dirty = false;
        if let Some(themes) = reloaded.themes {
            for error in &themes.errors {
                self.notify_warning(format!("Tema inválido: {error}"), cx);
            }
            self.themes = themes;
            appearance_dirty = true;
        }
        if let Some((text, result)) = reloaded.config {
            self.disk_text = text;
            self.disk_config = result.as_ref().ok().cloned().flatten();
            match result {
                Ok(None) => {}
                Err(error) => {
                    self.config_error = Some(error.to_string());
                    self.notify_config_error(
                        "config.toml no es válido",
                        Some(format!("{error}. Se usa la última configuración válida.")),
                        cx,
                    );
                }
                Ok(Some(config)) => {
                    self.config_error = None;
                    if config != self.config {
                        self.apply_config(config, cx);
                        appearance_dirty = true;
                        self.notify_info("Configuración recargada", None, None, cx);
                    }
                }
            }
            cx.emit(ModelEvent::ConfigFileChanged);
        }
        if appearance_dirty {
            self.apply_appearance(cx);
        }
        cx.notify();
    }

    /// Adopta una config válida: agentes y atajos. La apariencia la aplica
    /// el llamador con [`Self::apply_appearance`].
    pub(super) fn apply_config(&mut self, config: Config, cx: &mut Context<'_, Self>) {
        self.config = config;
        self.agents.reconfigure(&self.config);
        self.apply_link_settings(cx);
        if !self.config.agents.show_quota {
            self.quotas.clear();
        }
        let keymap = Keymap::resolve(&self.config.keymap);
        keymap.install(cx);
        for error in keymap.errors.clone() {
            self.notify_warning(error, cx);
        }
        cx.set_global(crate::keymap::ActiveKeymap(keymap));
    }

    /// Aplica tema, fuentes y tamaños de la config efectiva (la vista previa
    /// del panel de ajustes, si la hay) y re-estila las terminales.
    pub(crate) fn apply_appearance(&mut self, cx: &mut Context<'_, Self>) {
        let config = self.effective_config().clone();
        for warning in appearance::apply(cx, &config, &self.themes) {
            self.notify_warning(warning, cx);
        }
        cx.emit(ModelEvent::AppearanceChanged);
    }

    /// Cambia al siguiente tema del catálogo (solo en memoria: para fijarlo
    /// se edita `[ui] theme`).
    pub(crate) fn next_theme(&mut self, cx: &mut Context<'_, Self>) {
        let themes = &self.themes.themes;
        if themes.is_empty() {
            return;
        }
        let current = theme::state(cx).theme.meta.name.clone();
        let index = themes
            .iter()
            .position(|theme| theme.meta.name == current)
            .map_or(0, |index| (index + 1) % themes.len());
        let name = themes[index].meta.name.clone();
        self.preview_theme(name, cx);
    }

    /// Aplica el tema `name` solo en memoria y lo avisa: la paleta y
    /// «Siguiente tema» comparten el mismo aviso.
    pub(crate) fn preview_theme(&mut self, name: String, cx: &mut Context<'_, Self>) {
        self.config.ui.theme = name.clone();
        self.apply_appearance(cx);
        self.notify_info(
            format!("Tema: {name}. Para conservarlo, elígelo en Ajustes y guarda."),
            None,
            None,
            cx,
        );
        cx.notify();
    }
}
