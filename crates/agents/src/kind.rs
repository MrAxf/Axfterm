//! Identificador estable de un agente.
//!
//! `AgentKind` ya no es un `enum`: es la clave de una entrada del
//! [`AgentRegistry`](crate::AgentRegistry), de modo que los agentes definidos
//! por el usuario son ciudadanos de primera clase igual que los integrados.

use std::fmt;
use std::sync::Arc;

/// Id normalizado de un agente (`opencode`, `claude-code`, o uno del usuario).
///
/// Se normaliza a minúsculas sin espacios alrededor; clonarlo es barato.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AgentKind(Arc<str>);

impl AgentKind {
    /// Construye un id normalizado. Un id vacío es válido aquí; el registro
    /// es quien lo rechaza al fusionar agentes del usuario.
    pub fn new(id: impl AsRef<str>) -> Self {
        Self(Arc::from(id.as_ref().trim().to_ascii_lowercase()))
    }

    /// Id estable para logs, configuración y `session.json`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AgentKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "AgentKind({})", self.0)
    }
}

impl fmt::Display for AgentKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl PartialEq<str> for AgentKind {
    fn eq(&self, other: &str) -> bool {
        &*self.0 == other
    }
}

impl PartialEq<&str> for AgentKind {
    fn eq(&self, other: &&str) -> bool {
        &*self.0 == *other
    }
}

impl From<&str> for AgentKind {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_normalized() {
        let kind = AgentKind::new("  Claude-Code ");
        assert_eq!(kind.as_str(), "claude-code");
        assert_eq!(kind, "claude-code");
        assert_eq!(kind, AgentKind::from("CLAUDE-CODE"));
        assert_eq!(kind.to_string(), "claude-code");
    }
}
