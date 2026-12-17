//! Modelo de workspace de Axfterm: proyectos, árbol de paneles, pestañas,
//! foco y persistencia de sesión.
//!
//! El crate es puro: no depende de GPUI ni arranca PTYs. La app traduce las
//! operaciones del modelo a vistas y terminales, y guarda aparte el estado de
//! presentación (sidebar) y el runtime de agentes, indexado por `TabId`. Así
//! los invariantes se prueban sin ventana ni procesos.

mod dock;
mod error;
mod ids;
mod layout;
mod pane;
mod project;
mod session;
mod tab;
mod window;
mod workspace;

pub use dock::{DockState, MAX_CONTAINER_OWNERS, MAX_EXPANDED_DIRS};
pub use error::WorkspaceError;
pub use ids::{IdCounters, PaneId, ProjectId, TabId, TerminalId};
pub use layout::{Branch, Direction, MIN_RATIO, PaneTree, Rect, SplitAxis};
pub use pane::Pane;
pub use project::{Project, ProjectHost, posix_text};
pub use session::{
    MAX_SESSION_BYTES, SESSION_VERSION, SessionError, SessionLoad, WorkspaceSession,
    load_or_recover, load_session, save_session,
};
pub use tab::{AgentResume, Tab, TabResume};
pub use window::{WindowState, fit_rect};
pub use workspace::{Focus, NewTab, ProjectLayout, Workspace};
