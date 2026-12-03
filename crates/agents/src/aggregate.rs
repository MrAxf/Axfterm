//! Agregado de las sesiones de una pestaña (o de un proyecto) para la UI.

use crate::session::AgentSession;
use crate::state::AgentState;

/// Resumen de varias sesiones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentAggregate {
    /// Número de sesiones.
    pub total: usize,
    /// Sesión dominante (mayor prioridad; empate, la más reciente).
    pub dominant: AgentSession,
    /// Estado agregado.
    pub state: AgentState,
    /// Conteo por estado en orden de prioridad.
    pub breakdown: Vec<(AgentState, usize)>,
}

/// Agrega sesiones; `None` si no hay ninguna.
pub fn aggregate(sessions: &[AgentSession]) -> Option<AgentAggregate> {
    let dominant = sessions
        .iter()
        .max_by(|left, right| {
            left.state
                .priority()
                .cmp(&right.state.priority())
                .then(left.last_activity.cmp(&right.last_activity))
                .then(left.id.cmp(&right.id))
        })?
        .clone();
    let breakdown = AgentState::BY_PRIORITY
        .into_iter()
        .filter_map(|state| {
            let count = sessions
                .iter()
                .filter(|session| session.state == state)
                .count();
            (count > 0).then_some((state, count))
        })
        .collect();
    Some(AgentAggregate {
        total: sessions.len(),
        state: dominant.state,
        dominant,
        breakdown,
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::{AgentKind, AgentRegistry, AttentionKind, report::AgentReport};

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn session(id: u64, kind: &str, seconds: u64) -> AgentSession {
        let registry = AgentRegistry::default();
        let spec = registry
            .get(&AgentKind::new(kind))
            .cloned()
            .unwrap_or_else(|| panic!("agente integrado {kind}"));
        AgentSession::new(id, spec, 10 + id as u32, at(seconds))
    }

    #[test]
    fn aggregate_picks_the_highest_priority_and_breaks_down_states() {
        let mut working = session(1, "opencode", 1);
        working.apply_report(&AgentReport::new(AgentState::Working), at(2));
        let mut attention = session(2, "claude-code", 1);
        attention.apply_attention(Some(AttentionKind::Permission), None, at(3));
        let Some(aggregate) = aggregate(&[working, attention]) else {
            panic!("agregado");
        };
        assert_eq!(aggregate.total, 2);
        assert_eq!(aggregate.state, AgentState::NeedsAttention);
        assert_eq!(aggregate.dominant.kind(), &AgentKind::new("claude-code"));
        assert_eq!(
            aggregate.breakdown,
            vec![(AgentState::NeedsAttention, 1), (AgentState::Working, 1)]
        );
    }

    #[test]
    fn aggregate_ties_go_to_the_most_recent_session() {
        let first = session(1, "opencode", 1);
        let second = session(2, "opencode", 2);
        let Some(aggregate) = aggregate(&[first, second]) else {
            panic!("agregado");
        };
        assert_eq!(aggregate.dominant.id, 2);
        assert!(super::aggregate(&[]).is_none());
    }
}
