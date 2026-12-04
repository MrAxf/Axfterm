//! Historial de las terminales entre ejecuciones: almacén en disco y limpieza
//! de la instantánea antes de guardarla.

mod cleanup;
mod store;

pub(crate) use cleanup::{AgentContext, clean};
pub(crate) use store::HistoryStore;
