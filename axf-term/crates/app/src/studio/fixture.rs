//! Workspace de demostración de Studio: tres proyectos, tres paneles y
//! agentes sintéticos en todos los estados interesantes.

use std::path::Path;
use std::time::{Duration, SystemTime};

use axf_agents::{AgentState, AttentionKind};
use axf_config::Config;
use axf_workspace::{Branch, ProjectHost, SplitAxis, TabId, Workspace};

/// Agente sintético que se siembra en una pestaña de la demo.
#[derive(Clone, Debug)]
pub(crate) struct SeededAgent {
    pub(crate) tab: TabId,
    pub(crate) binary: &'static str,
    pub(crate) state: AgentState,
    pub(crate) attention: Option<AttentionKind>,
    pub(crate) message: Option<&'static str>,
    pub(crate) progress: Option<u8>,
    pub(crate) age: Duration,
}

/// Lo que se siembra en el modelo una vez creado.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seed {
    /// Agentes sintéticos (congelan la detección real).
    pub(crate) agents: Vec<SeededAgent>,
    /// Pestañas de shell en las que se escribe algo para que no estén vacías.
    pub(crate) shells: Vec<TabId>,
}

/// Demo construida antes de abrir la ventana.
#[derive(Debug)]
pub(crate) struct Demo {
    pub(crate) workspace: Workspace,
    pub(crate) seed: Seed,
}

/// Construye la demo con proyectos bajo `home/projects`.
pub(crate) fn demo(home: &Path, config: &Config) -> anyhow::Result<Demo> {
    let profile = config
        .default_profile()
        .map(|profile| profile.id.clone())
        .ok_or_else(|| anyhow::anyhow!("la config de Studio no tiene perfiles"))?;
    let mut workspace = Workspace::empty();
    let mut project = |name: &str| -> anyhow::Result<_> {
        let root = home.join("projects").join(name);
        std::fs::create_dir_all(root.join("src"))?;
        std::fs::create_dir_all(root.join("docs"))?;
        for file in ["README.md", "Cargo.toml", "CHANGELOG.md"] {
            std::fs::write(
                root.join(file),
                "# demo
",
            )?;
        }
        Ok(workspace.add_project(&root, ProjectHost::Local, None)?)
    };
    let atlas = project("atlas")?;
    let web = project("web-app")?;
    let infra = project("infra")?;

    let first = workspace.focused().pane;
    let shell = workspace
        .open_tab(atlas, profile.clone(), "pwsh", None)?
        .tab;
    let claude = workspace
        .open_tab(atlas, profile.clone(), "claude", None)?
        .tab;
    let right = workspace.split_pane(first, SplitAxis::Horizontal, Branch::Second, None)?;
    let opencode = workspace
        .open_tab(web, profile.clone(), "opencode", Some(right))?
        .tab;
    let server = workspace
        .open_tab(web, profile.clone(), "dev server", Some(right))?
        .tab;
    let bottom = workspace.split_pane(right, SplitAxis::Vertical, Branch::Second, None)?;
    let codex = workspace
        .open_tab(infra, profile.clone(), "codex", Some(bottom))?
        .tab;
    let gemini = workspace
        .open_tab(infra, profile.clone(), "gemini", Some(bottom))?
        .tab;
    let copilot = workspace
        .open_tab(infra, profile, "copilot", Some(bottom))?
        .tab;
    workspace.focus_tab(server)?;
    workspace.focus_tab(codex)?;
    workspace.focus_tab(shell)?;

    let agents = vec![
        SeededAgent {
            tab: claude,
            binary: "claude",
            state: AgentState::Working,
            attention: None,
            message: Some("Refactorizando el parser OSC"),
            progress: Some(62),
            age: Duration::from_secs(4 * 60 + 12),
        },
        SeededAgent {
            tab: opencode,
            binary: "opencode",
            state: AgentState::NeedsAttention,
            attention: Some(AttentionKind::Permission),
            message: Some("¿Editar src/main.rs?"),
            progress: None,
            age: Duration::from_secs(95),
        },
        SeededAgent {
            tab: codex,
            binary: "codex",
            state: AgentState::Finished,
            attention: None,
            message: Some("Tests en verde"),
            progress: None,
            age: Duration::from_secs(17 * 60),
        },
        SeededAgent {
            tab: gemini,
            binary: "gemini",
            state: AgentState::Error,
            attention: None,
            message: Some("Cuota agotada"),
            progress: None,
            age: Duration::from_secs(3 * 60),
        },
        SeededAgent {
            tab: copilot,
            binary: "copilot",
            state: AgentState::Idle,
            attention: None,
            message: None,
            progress: None,
            age: Duration::from_secs(40),
        },
    ];
    Ok(Demo {
        workspace,
        seed: Seed {
            agents,
            shells: vec![shell, server],
        },
    })
}

/// Momento de inicio de un agente sembrado.
pub(crate) fn started_at(age: Duration) -> SystemTime {
    SystemTime::now()
        .checked_sub(age)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}
