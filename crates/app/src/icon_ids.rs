//! Resolución de ids de icono que llegan de la config y del registro de
//! agentes (`tabler/…`, `brand/…`, `generic/agent`) al catálogo de `axf_ui`.

use axf_ui::icons;

/// Icono genérico de terminal.
const TERMINAL: &str = "ui/terminal-2";
/// Icono genérico de agente.
const AGENT: &str = "ui/robot";

/// Alias de ids externos a ids del catálogo.
const ALIASES: &[(&str, &str)] = &[
    ("brand/codex", "brand/openai"),
    ("generic/agent", AGENT),
    ("generic/terminal", TERMINAL),
];

/// Ruta del asset para un id, con respaldo `fallback` si no existe.
pub(crate) fn resolve(id: Option<&str>, fallback: &'static str) -> &'static str {
    let Some(id) = id else {
        return path_or(fallback);
    };
    let id = ALIASES
        .iter()
        .find(|(alias, _)| *alias == id)
        .map_or(id, |(_, target)| *target);
    icons::by_id(id)
        .or_else(|| {
            id.strip_prefix("tabler/")
                .and_then(|name| icons::by_id(&format!("ui/{name}")))
        })
        .unwrap_or_else(|| path_or(fallback))
}

/// Icono de perfil.
pub(crate) fn profile(id: Option<&str>) -> &'static str {
    resolve(id, TERMINAL)
}

/// Icono de agente.
pub(crate) fn agent(id: &str) -> &'static str {
    resolve(Some(id), AGENT)
}

fn path_or(id: &'static str) -> &'static str {
    icons::by_id(id).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_and_prefixes_resolve() {
        assert_eq!(Some(agent("brand/codex")), icons::by_id("brand/openai"));
        assert_eq!(
            Some(profile(Some("tabler/terminal-2"))),
            icons::by_id(TERMINAL)
        );
        assert_eq!(Some(profile(Some("nope/nope"))), icons::by_id(TERMINAL));
        assert_eq!(Some(agent("generic/agent")), icons::by_id(AGENT));
    }

    #[test]
    fn every_builtin_agent_icon_exists() {
        for spec in axf_agents::AgentRegistry::default().specs() {
            assert!(
                icons::by_id(&spec.icon).is_some() || agent(&spec.icon) != path_or(AGENT),
                "icono sin asset: {}",
                spec.icon
            );
        }
    }
}
