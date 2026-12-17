//! Workspace de demostración de Studio: tres proyectos con sus paneles (tres
//! en el que se ve) y agentes sintéticos en todos los estados interesantes.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axf_agents::{AgentState, AttentionKind};
use axf_config::Config;
use axf_workspace::{Branch, ProjectHost, ProjectId, SplitAxis, TabId, Workspace};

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
    /// Pestaña de agente y raíz de su repo: su tarjeta muestra lo tocado.
    pub(crate) agent_changes: Option<(TabId, ProjectId, PathBuf)>,
}

/// Demo construida antes de abrir la ventana.
#[derive(Debug)]
pub(crate) struct Demo {
    pub(crate) workspace: Workspace,
    pub(crate) seed: Seed,
}

/// Perfiles SSH de muestra: (id, nombre, host, usuario, puerto).
pub(crate) const SSH_PROFILES: &[(&str, &str, &str, Option<&str>, Option<u16>)] = &[
    (
        "prod",
        "Producción",
        "prod.example.com",
        Some("deploy"),
        None,
    ),
    ("staging", "Staging", "10.0.4.20", Some("ci"), Some(2222)),
];

/// Hosts de muestra de `~/.ssh/config` para el asistente.
pub(crate) const SSH_CONFIG_HOSTS: &[&str] = &["bastion", "build-box", "nas"];

/// Perfiles SSH de muestra en forma de [`axf_config::Profile`].
pub(crate) fn ssh_profiles(binary: &str) -> Vec<axf_config::Profile> {
    SSH_PROFILES
        .iter()
        .map(|(id, name, host, user, port)| {
            let target = axf_config::SshTarget {
                host: (*host).to_owned(),
                user: user.map(str::to_owned),
                port: *port,
                identity: None,
            };
            axf_config::Profile::ssh(*id, *name, target, binary)
        })
        .collect()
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
    // Dos proyectos remotos sobre el mismo perfil, sin pestañas: no se
    // lanza `ssh` al capturar.
    let prod = SSH_PROFILES[0].0;
    for root in ["~/deploy", "/srv/api"] {
        workspace.add_project(root, ProjectHost::ssh(prod), Some(prod.into()))?;
    }
    // Cada proyecto es su propio repo (si no, heredarían el que contenga
    // la carpeta de Studio); solo atlas tiene cambios.
    let atlas_root = home.join("projects").join("atlas");
    seed_git_repo(&atlas_root, true);
    seed_git_repo(&home.join("projects").join("web-app"), false);
    seed_git_repo(&home.join("projects").join("infra"), false);

    let first = workspace.focused().pane;
    let shell = workspace
        .open_tab(atlas, profile.clone(), "pwsh", None)?
        .tab;
    let claude = workspace
        .open_tab(atlas, profile.clone(), "claude", None)?
        .tab;
    let right = workspace.split_pane(first, SplitAxis::Horizontal, Branch::Second, None)?;
    let tests = workspace
        .open_tab(atlas, profile.clone(), "tests", Some(right))?
        .tab;
    let bottom = workspace.split_pane(right, SplitAxis::Vertical, Branch::Second, None)?;
    let codex = workspace
        .open_tab(atlas, profile.clone(), "codex", Some(bottom))?
        .tab;

    let opencode = workspace
        .open_tab(web, profile.clone(), "opencode", None)?
        .tab;
    let side = workspace.split_pane(
        workspace.focused().pane,
        SplitAxis::Horizontal,
        Branch::Second,
        None,
    )?;
    let server = workspace
        .open_tab(web, profile.clone(), "dev server", Some(side))?
        .tab;

    let gemini = workspace
        .open_tab(infra, profile.clone(), "gemini", None)?
        .tab;
    let copilot = workspace.open_tab(infra, profile, "copilot", None)?.tab;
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
            shells: vec![shell, tests, server],
            agent_changes: Some((claude, atlas, atlas_root)),
        },
    })
}

/// Convierte `root` en un repo con un commit y, con `dirty`, cambios de
/// todos los tipos (preparado, modificado, borrado y sin seguimiento) para
/// el panel Git. Sin git instalado se queda como carpeta normal.
fn seed_git_repo(root: &Path, dirty: bool) {
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args([
                "-c",
                "user.name=Studio",
                "-c",
                "user.email=studio@axfterm.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output();
        match output {
            Ok(output) if output.status.success() => true,
            Ok(output) => {
                tracing::warn!(
                    "studio: git {args:?}: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                );
                false
            }
            Err(error) => {
                tracing::warn!("studio: git no disponible: {error}");
                false
            }
        }
    };
    // La carpeta de Studio sobrevive entre capturas: se parte de cero.
    let _ = std::fs::remove_dir_all(root.join(".git"));
    let _ = std::fs::remove_file(root.join("docs").join("notas.md"));
    let write = |rel: &str, text: &str| {
        let _ = std::fs::write(root.join(rel), text);
    };
    write("src/main.rs", "fn main() {\n    atlas::run();\n}\n");
    write("src/lib.rs", "pub fn run() {}\n");
    if !(git(&["init", "-q", "-b", "main"])
        && git(&["add", "-A"])
        && git(&["commit", "-q", "-m", "inicial"])
        && dirty)
    {
        return;
    }
    write(
        "src/lib.rs",
        "//! Atlas.\n\npub fn run() {\n    parse();\n}\n\nfn parse() {}\n",
    );
    write("Cargo.toml", "[package]\nname = \"atlas\"\n");
    git(&["add", "Cargo.toml"]);
    write(
        "src/main.rs",
        "fn main() {\n    atlas::run();\n    atlas::run();\n}\n",
    );
    let _ = std::fs::remove_file(root.join("CHANGELOG.md"));
    write("docs/notas.md", "# Notas\n\nPendiente: OSC 133.\n");
}

/// Momento de inicio de un agente sembrado.
pub(crate) fn started_at(age: Duration) -> SystemTime {
    SystemTime::now()
        .checked_sub(age)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Carpetas remotas de muestra para el explorador SSH: sin conectar.
#[derive(Debug, Default)]
pub(crate) struct StudioFolders;

impl StudioFolders {
    const HOME: &'static str = "/home/deploy";

    fn children(dir: &str) -> &'static [&'static str] {
        match dir {
            "/" => &["etc", "home", "opt", "srv", "var"],
            "/home" => &["deploy"],
            Self::HOME => &[".config", "api", "backups", "infra", "scripts", "web"],
            "/srv" => &["api", "static"],
            _ => &[],
        }
    }
}

impl crate::folder_browser::FolderSource for StudioFolders {
    fn home(&self) -> Result<String, String> {
        Ok(Self::HOME.to_owned())
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, String> {
        Ok(Self::children(dir)
            .iter()
            .map(|name| (*name).to_owned())
            .collect())
    }

    fn probe(&self, dir: &str) -> Result<String, String> {
        Ok(dir.to_owned())
    }
}
