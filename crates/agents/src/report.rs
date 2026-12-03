//! Reporte de estado de un agente (entrada del protocolo OSC 7501).
//!
//! La app traduce el `ProgramStatus` que parsea el motor de terminal a este
//! tipo; el crate no depende del motor.

use crate::state::{AgentState, AttentionKind};

/// Reporte de estado. Cada reporte reemplaza el registro completo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentReport {
    /// Estado nuevo.
    pub state: AgentState,
    /// `clear` retira el registro y deja la sesión inactiva.
    pub clear: bool,
    /// Motivo de la atención (`blocked`).
    pub attention: Option<AttentionKind>,
    /// Progreso 0–100, si lo hay.
    pub progress: Option<u8>,
    /// Nombre estable del programa (`app`); decide a qué agente se aplica.
    pub app: Option<String>,
    /// Etiqueta corta (`title`).
    pub title: Option<String>,
    /// Una línea de detalle (`msg`).
    pub message: Option<String>,
    /// Identificador de registro del protocolo, si lo trae.
    pub id: Option<String>,
}

impl AgentReport {
    /// Informe de estado simple.
    pub fn new(state: AgentState) -> Self {
        Self {
            state,
            clear: false,
            attention: None,
            progress: None,
            app: None,
            title: None,
            message: None,
            id: None,
        }
    }

    /// Informe que retira el registro.
    pub fn clear() -> Self {
        let mut report = Self::new(AgentState::Idle);
        report.clear = true;
        report
    }

    /// Mismo informe con `app` fijada.
    pub fn with_app(mut self, app: impl Into<String>) -> Self {
        self.app = Some(app.into());
        self
    }
}
