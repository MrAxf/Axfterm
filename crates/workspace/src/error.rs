//! Errores de las operaciones del modelo de workspace.

use std::path::PathBuf;

use crate::{PaneId, ProjectId, TabId};

/// Operación del modelo rechazada; el workspace queda intacto.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    /// Proyecto inexistente en el modelo.
    #[error("proyecto desconocido: {0}")]
    UnknownProject(ProjectId),
    /// Panel inexistente en el modelo.
    #[error("panel desconocido: {0}")]
    UnknownPane(PaneId),
    /// Pestaña inexistente en el modelo.
    #[error("pestaña desconocida: {0}")]
    UnknownTab(TabId),
    /// La ruta no se pudo resolver.
    #[error("no se pudo abrir la carpeta {path}: {message}")]
    InvalidRoot {
        /// Ruta pedida.
        path: String,
        /// Causa del sistema de archivos.
        message: String,
    },
    /// La ruta existe pero no es una carpeta.
    #[error("la ruta no es una carpeta: {0}")]
    NotADirectory(PathBuf),
    /// Host o ruta remota inválida.
    #[error("proyecto remoto inválido: {message}")]
    InvalidHost {
        /// Motivo accionable.
        message: String,
    },
    /// Un título de pestaña vacío no es un nombre válido.
    #[error("el título de la pestaña no puede estar vacío")]
    EmptyTitle,
    /// Un nombre de proyecto vacío no es válido.
    #[error("el nombre del proyecto no puede estar vacío")]
    EmptyProjectName,
    /// Una terminal solo se mueve dentro de su proyecto.
    #[error("una terminal no se puede mover a otro proyecto")]
    CrossProjectMove {
        /// Pestaña que se intentó mover.
        tab: TabId,
        /// Proyecto de destino.
        project: ProjectId,
    },
    /// El panel es de otro proyecto.
    #[error("el panel {pane} no pertenece al proyecto {project}")]
    ForeignPane {
        /// Panel pedido.
        pane: PaneId,
        /// Proyecto de la pestaña.
        project: ProjectId,
    },
    /// No hay un panel donde colocar la pestaña.
    #[error("el workspace no tiene paneles")]
    NoPane,
}
