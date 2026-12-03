//! Lado del modelo del panel de ajustes: vista previa de la apariencia y
//! escritura de `config.toml` fuera del hilo de UI.

use axf_config::{Config, ConfigError};
use axf_ui::gpui::{Context, Task};

use super::AppModel;
use super::reload::read_config;

/// Resultado de guardar los ajustes.
#[derive(Debug)]
pub(crate) enum SaveOutcome {
    /// Texto escrito.
    Saved(String),
    /// El archivo cambió desde que se abrió el panel: su texto y su config
    /// si es válida.
    Conflict {
        text: Option<String>,
        config: Option<Box<Config>>,
    },
    /// Error de validación o de disco.
    Failed(String),
}

/// Lo que necesita una escritura.
#[derive(Clone, Debug)]
pub(crate) struct SaveRequest {
    pub(crate) base: Config,
    pub(crate) draft: Config,
    /// Texto que se espera encontrar; `None` sobrescribe sin comprobar.
    pub(crate) expected: Option<String>,
}

impl AppModel {
    /// Config que manda en la apariencia: la vista previa o la vigente.
    pub(crate) fn effective_config(&self) -> &Config {
        self.preview.as_ref().unwrap_or(&self.config)
    }

    /// Activa (`Some`) o quita (`None`) la vista previa del panel.
    pub(crate) fn set_preview(&mut self, preview: Option<Config>, cx: &mut Context<'_, Self>) {
        if self.preview == preview {
            return;
        }
        self.preview = preview;
        self.apply_appearance(cx);
        cx.notify();
    }

    /// Config del archivo y su texto, para abrir el panel. Si el archivo no
    /// es válido se parte de la config vigente.
    pub(crate) fn settings_base(&self) -> (Config, Option<String>) {
        let base = self
            .disk_config
            .clone()
            .unwrap_or_else(|| self.config.clone());
        (base, self.disk_text.clone())
    }

    /// Escribe el borrador en segundo plano.
    pub(crate) fn write_settings(
        &self,
        request: SaveRequest,
        cx: &mut Context<'_, Self>,
    ) -> Task<SaveOutcome> {
        let path = self.paths.config.clone();
        cx.background_executor().spawn(async move {
            let written = match &request.expected {
                Some(expected) => {
                    axf_config::write_config_checked(&path, expected, &request.base, &request.draft)
                }
                None => axf_config::write_config(&path, &request.base, &request.draft),
            };
            match written {
                Ok(text) => SaveOutcome::Saved(text),
                Err(ConfigError::Conflict { .. }) => {
                    let (text, parsed) = read_config(&path);
                    SaveOutcome::Conflict {
                        text,
                        config: parsed.ok().flatten().map(Box::new),
                    }
                }
                Err(error) => SaveOutcome::Failed(error.to_string()),
            }
        })
    }

    /// Adopta lo que el panel acaba de escribir. Cuando el watcher lea el
    /// mismo archivo la config coincidirá y no se aplicará dos veces.
    pub(crate) fn adopt_saved(&mut self, config: Config, text: String, cx: &mut Context<'_, Self>) {
        self.disk_text = Some(text);
        self.disk_config = Some(config.clone());
        self.config_error = None;
        self.preview = None;
        self.apply_config(config, cx);
        self.apply_appearance(cx);
        cx.notify();
    }
}
