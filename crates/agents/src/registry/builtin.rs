//! Tabla de agentes integrados.
//!
//! Añadir un agente es añadir una fila; ningún otro módulo cambia.

use super::{AgentSpec, SessionIdFormat, SettleQuirks};
use crate::kind::AgentKind;
use crate::title::{TitleMatch, TitleRule, TitleSignal};

/// Fila estática de la tabla.
struct Builtin {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    binaries: &'static [&'static str],
    script_markers: &'static [&'static str],
    helpers: &'static [&'static str],
    app_aliases: &'static [&'static str],
    resume_args: &'static [&'static str],
    resume_session_args: &'static [&'static str],
    session_id: SessionIdFormat,
    title_hints: fn() -> Vec<TitleRule>,
    quirks: SettleQuirks,
    /// Aparece en los accesos para abrirlo (botones, paleta, menús).
    launchable: bool,
    /// Prefijos de la fila de entrada de su TUI.
    input_markers: &'static [&'static str],
    /// Variables de entorno que Axfterm pone en el shell de cada pestaña
    /// para que el agente arranque como se espera.
    env: &'static [(&'static str, &'static str)],
}

const NO_QUIRKS: SettleQuirks = SettleQuirks {
    report_idle_finishes_work: false,
    report_idle_keeps_finished: false,
    title_idle_finishes_work: false,
};

const TABLE: &[Builtin] = &[
    Builtin {
        id: "opencode",
        label: "OpenCode",
        icon: "brand/opencode",
        binaries: &["opencode", "opencode2"],
        script_markers: &["opencode-ai"],
        helpers: &["opencode-pty"],
        app_aliases: &["opencode-ai"],
        resume_args: &["--continue"],
        resume_session_args: &["--session", "{id}"],
        session_id: SessionIdFormat::OpenCodeSes,
        title_hints: Vec::new,
        // OpenCode 2 no emite `done`: al acabar un turno reporta `idle` en el
        // registro raíz y `clear` en el de la sesión.
        quirks: SettleQuirks {
            report_idle_finishes_work: true,
            report_idle_keeps_finished: true,
            title_idle_finishes_work: false,
        },
        launchable: true,
        input_markers: &[],
        env: &[],
    },
    Builtin {
        id: "copilot",
        label: "Copilot",
        icon: "brand/copilot",
        // `copilot-runtime` es binario propio en algunas instalaciones; bajo
        // `copilot` queda podado como parte de su subárbol.
        binaries: &["copilot", "copilot-runtime"],
        script_markers: &["@github/copilot"],
        helpers: &[],
        app_aliases: &["github-copilot", "copilot-cli"],
        resume_args: &["--continue"],
        resume_session_args: &["--resume={id}"],
        session_id: SessionIdFormat::Uuid,
        title_hints: Vec::new,
        quirks: NO_QUIRKS,
        launchable: true,
        input_markers: &[">", "❯"],
        env: &[],
    },
    Builtin {
        id: "claude-code",
        label: "Claude Code",
        icon: "brand/claude",
        binaries: &["claude"],
        script_markers: &["@anthropic-ai/claude-code"],
        helpers: &[],
        app_aliases: &["claude"],
        resume_args: &["--continue"],
        resume_session_args: &["--resume", "{id}"],
        session_id: SessionIdFormat::Uuid,
        title_hints: claude_code_title_hints,
        quirks: SettleQuirks {
            report_idle_finishes_work: false,
            report_idle_keeps_finished: false,
            title_idle_finishes_work: true,
        },
        launchable: true,
        input_markers: &[">"],
        // Pantalla completa (pantalla alternativa) siempre: si no, una sesión
        // cerrada en sus primeros 10 s (pestaña cerrada, salir de la app)
        // cuenta como arranque fallido y las siguientes caen al modo clásico,
        // que crece en la pantalla principal y deja restos en el historial.
        env: &[("CLAUDE_CODE_NO_FLICKER", "1")],
    },
    Builtin {
        id: "agy",
        label: "Antigravity",
        icon: "brand/antigravity",
        // `antigravity` es también el nombre del IDE; solo cuenta si el
        // proceso cuelga del PTY de la pestaña.
        binaries: &["agy", "antigravity"],
        script_markers: &[],
        helpers: &[],
        app_aliases: &["antigravity"],
        resume_args: &[],
        resume_session_args: &[],
        session_id: SessionIdFormat::None,
        title_hints: Vec::new,
        quirks: NO_QUIRKS,
        launchable: true,
        input_markers: &[">"],
        env: &[],
    },
    Builtin {
        id: "gemini",
        label: "Gemini",
        icon: "brand/gemini",
        binaries: &["gemini"],
        script_markers: &["@google/gemini-cli"],
        helpers: &[],
        app_aliases: &["gemini-cli"],
        resume_args: &[],
        resume_session_args: &[],
        session_id: SessionIdFormat::None,
        title_hints: Vec::new,
        quirks: NO_QUIRKS,
        launchable: false,
        input_markers: &[">"],
        env: &[],
    },
    Builtin {
        id: "codex",
        label: "Codex",
        icon: "brand/codex",
        // El paquete npm lanza un binario nativo con el triple en el nombre.
        binaries: &[
            "codex",
            "codex-x86_64-pc-windows-msvc",
            "codex-aarch64-pc-windows-msvc",
            "codex-x86_64-unknown-linux-musl",
            "codex-aarch64-unknown-linux-musl",
            "codex-x86_64-apple-darwin",
            "codex-aarch64-apple-darwin",
        ],
        script_markers: &["@openai/codex"],
        helpers: &[],
        app_aliases: &["openai-codex"],
        resume_args: &["resume", "--last"],
        resume_session_args: &["resume", "{id}"],
        session_id: SessionIdFormat::Uuid,
        title_hints: Vec::new,
        quirks: NO_QUIRKS,
        launchable: true,
        input_markers: &["›"],
        env: &[],
    },
];

/// Claude Code pone en el título un glifo inicial: `✳` cuando espera el
/// siguiente prompt y un fotograma de spinner (braille o `·✢✶✻✽`) mientras
/// trabaja.
///
/// PENDIENTE DE VALIDAR: los patrones exactos se confirmarán con un spike
/// contra el CLI real (versiones nativa y npm); hasta entonces OSC 7501 y el
/// árbol de procesos siguen siendo la fuente principal.
fn claude_code_title_hints() -> Vec<TitleRule> {
    vec![
        // `✳` es lo bastante propio de Claude para identificarlo sin proceso
        // visible (WSL); el spinner braille lo usan muchos otros CLI.
        TitleRule::identifying(TitleMatch::LeadingChar("✳".into()), TitleSignal::Idle),
        TitleRule::new(
            TitleMatch::LeadingRange('\u{2800}', '\u{28FF}'),
            TitleSignal::Working,
        ),
        TitleRule::new(
            TitleMatch::LeadingChar("·✢✶✻✽".into()),
            TitleSignal::Working,
        ),
    ]
}

/// Especificaciones integradas, en el orden estable de la UI.
pub(super) fn specs() -> Vec<AgentSpec> {
    TABLE.iter().map(to_spec).collect()
}

fn to_spec(row: &Builtin) -> AgentSpec {
    let owned = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
    AgentSpec {
        id: AgentKind::new(row.id),
        label: row.label.to_owned(),
        icon: row.icon.to_owned(),
        command: row.binaries.first().copied().unwrap_or(row.id).to_owned(),
        binaries: owned(row.binaries),
        script_markers: owned(row.script_markers),
        helpers: owned(row.helpers),
        app_aliases: owned(row.app_aliases),
        resume_args: owned(row.resume_args),
        resume_session_args: owned(row.resume_session_args),
        session_id: row.session_id,
        title_hints: (row.title_hints)(),
        quirks: row.quirks,
        launchable: row.launchable,
        input_markers: owned(row.input_markers),
        env: row
            .env
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    }
}
