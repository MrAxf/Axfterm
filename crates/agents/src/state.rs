//! Estados de agente, su prioridad, el motivo de una atención y las
//! transiciones que produce la máquina de estados.

/// Estado de una sesión de agente.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AgentState {
    /// El proceso terminó y no dejó un resultado visible.
    #[default]
    Stopped,
    /// Proceso vivo sin trabajo activo.
    Idle,
    /// Terminó con un resultado que el usuario aún no ha visto.
    Finished,
    /// Falló.
    Error,
    /// Procesando.
    Working,
    /// Requiere intervención del usuario.
    NeedsAttention,
}

impl AgentState {
    /// Todos los estados, del más al menos prioritario.
    pub const BY_PRIORITY: [Self; 6] = [
        Self::NeedsAttention,
        Self::Working,
        Self::Error,
        Self::Finished,
        Self::Idle,
        Self::Stopped,
    ];

    /// Prioridad de presentación cuando varias sesiones compiten:
    /// `NeedsAttention` > `Working` > `Error` > `Finished` > `Idle` > `Stopped`.
    pub const fn priority(self) -> u8 {
        match self {
            Self::NeedsAttention => 5,
            Self::Working => 4,
            Self::Error => 3,
            Self::Finished => 2,
            Self::Idle => 1,
            Self::Stopped => 0,
        }
    }

    /// Etiqueta visible.
    pub const fn label(self) -> &'static str {
        match self {
            Self::NeedsAttention => "Atención",
            Self::Working => "Trabajando",
            Self::Error => "Error",
            Self::Finished => "Terminado",
            Self::Idle => "Inactivo",
            Self::Stopped => "Detenido",
        }
    }

    /// `true` si es un resultado pendiente de revisar.
    pub const fn is_terminal_alert(self) -> bool {
        matches!(self, Self::Finished | Self::Error | Self::NeedsAttention)
    }

    /// `true` si ya no representa trabajo en curso.
    pub const fn is_settled(self) -> bool {
        matches!(
            self,
            Self::Finished | Self::Error | Self::Stopped | Self::Idle
        )
    }

    /// Estado a partir de la clave de OSC 7501. `clear` no es un estado.
    pub fn from_protocol(state: &str) -> Option<Self> {
        match state.trim().to_ascii_lowercase().as_str() {
            "idle" => Some(Self::Idle),
            "working" => Some(Self::Working),
            "blocked" => Some(Self::NeedsAttention),
            "done" => Some(Self::Finished),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// Motivo de una atención.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttentionKind {
    /// Aprobación de una acción.
    Permission,
    /// Respuesta escrita.
    Question,
    /// Login o credenciales.
    Auth,
}

impl AttentionKind {
    /// Etiqueta visible.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Permission => "permiso",
            Self::Question => "pregunta",
            Self::Auth => "autenticación",
        }
    }

    /// Clave del protocolo.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Question => "question",
            Self::Auth => "auth",
        }
    }

    /// Kind de OSC 7501; cualquier otro valor cuenta como `None`.
    pub fn from_protocol(kind: &str) -> Option<Self> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "permission" => Some(Self::Permission),
            "question" => Some(Self::Question),
            "auth" => Some(Self::Auth),
            _ => None,
        }
    }
}

/// Cambio de estado de una sesión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentTransition {
    /// Estado anterior.
    pub from: AgentState,
    /// Estado nuevo.
    pub to: AgentState,
    /// `true` si merece un aviso (atención, terminado o error).
    pub notify: bool,
}

impl AgentTransition {
    /// Transición entre dos estados; avisa si entra en una alerta nueva.
    pub(crate) fn new(from: AgentState, to: AgentState) -> Self {
        Self {
            from,
            to,
            notify: to.is_terminal_alert() && from != to,
        }
    }

    /// Sin cambio de estado y sin aviso.
    pub(crate) fn unchanged(state: AgentState) -> Self {
        Self {
            from: state,
            to: state,
            notify: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_follows_the_adr() {
        let priorities: Vec<u8> = AgentState::BY_PRIORITY
            .iter()
            .map(|state| state.priority())
            .collect();
        assert_eq!(priorities, vec![5, 4, 3, 2, 1, 0]);
    }

    #[test]
    fn protocol_states_and_kinds_map_without_guessing() {
        assert_eq!(
            AgentState::from_protocol("blocked"),
            Some(AgentState::NeedsAttention)
        );
        assert_eq!(
            AgentState::from_protocol("done"),
            Some(AgentState::Finished)
        );
        assert_eq!(AgentState::from_protocol("clear"), None);
        assert_eq!(AgentState::from_protocol("desconocido"), None);
        assert_eq!(
            AttentionKind::from_protocol("permission"),
            Some(AttentionKind::Permission)
        );
        assert_eq!(AttentionKind::from_protocol("otro"), None);
    }

    #[test]
    fn transitions_notify_only_new_alerts() {
        assert!(AgentTransition::new(AgentState::Working, AgentState::Finished).notify);
        assert!(!AgentTransition::new(AgentState::Finished, AgentState::Finished).notify);
        assert!(!AgentTransition::new(AgentState::Idle, AgentState::Working).notify);
        assert!(!AgentTransition::unchanged(AgentState::Error).notify);
    }
}
