//! Guardado de la sesión con debounce y escritura fuera del hilo de UI.

use std::time::Duration;

use axf_ui::gpui::Context;

use super::AppModel;

/// Espera tras el último cambio antes de escribir.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Estado del guardado.
#[derive(Debug)]
pub(super) struct Persist {
    /// `false` si el archivo existente es de una versión futura.
    enabled: bool,
    generation: u64,
}

impl Persist {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            generation: 0,
        }
    }
}

impl AppModel {
    /// Programa el guardado; solo escribe el último de una ráfaga.
    pub(super) fn schedule_save(&mut self, cx: &mut Context<'_, Self>) {
        if !self.persist.enabled {
            return;
        }
        self.persist.generation = self.persist.generation.wrapping_add(1);
        let generation = self.persist.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            let Ok(Some((path, document))) = this.update(cx, |model, _| {
                (model.persist.generation == generation)
                    .then(|| (model.paths.session.clone(), model.workspace.to_session()))
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) = axf_workspace::save_session(&path, &document) {
                        tracing::warn!("no se pudo guardar la sesión: {error}");
                    }
                })
                .await;
        })
        .detach();
    }

    /// Guardado síncrono al salir (la ventana se cierra después).
    pub(crate) fn save_now(&mut self) {
        if !self.persist.enabled {
            return;
        }
        self.persist.generation = self.persist.generation.wrapping_add(1);
        let document = self.workspace.to_session();
        if let Err(error) = axf_workspace::save_session(&self.paths.session, &document) {
            tracing::warn!("no se pudo guardar la sesión: {error}");
        }
    }
}
