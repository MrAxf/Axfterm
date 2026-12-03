//! Reglas de apertura: qué comandos ofrece cada tipo de archivo.
//!
//! El conocimiento integrado es una tabla ([`BUILTIN`]). Las reglas del
//! usuario se evalúan antes y gana la primera regla con algún patrón que
//! coincida.

use crate::pattern::PatternSet;
use axf_config::{ActionCwd, FileAction, FileRule, FilesConfig};

/// Una acción integrada: `(etiqueta, comando, cwd)`. La primera es la
/// predeterminada.
type BuiltinAction = (&'static str, &'static str, ActionCwd);

/// Regla integrada: `(id, nombre, patrones, acciones)`.
type BuiltinRule = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [BuiltinAction],
);

const ROOT: ActionCwd = ActionCwd::Root;
const DIR: ActionCwd = ActionCwd::FileDir;

/// Reglas integradas en orden de prioridad.
pub const BUILTIN: &[BuiltinRule] = &[
    (
        "docker-compose",
        "Docker Compose",
        &[
            "docker-compose*.yml",
            "docker-compose*.yaml",
            "compose.yml",
            "compose.yaml",
            "compose.*.yml",
            "compose.*.yaml",
        ],
        &[
            (
                "Levantar (en segundo plano)",
                "docker compose -f {path} up -d",
                DIR,
            ),
            ("Levantar", "docker compose -f {path} up", DIR),
            (
                "Reconstruir y levantar",
                "docker compose -f {path} up -d --build",
                DIR,
            ),
            ("Parar", "docker compose -f {path} down", DIR),
            ("Logs", "docker compose -f {path} logs -f", DIR),
            ("Estado", "docker compose -f {path} ps", DIR),
        ],
    ),
    (
        "dockerfile",
        "Dockerfile",
        &[
            "Dockerfile",
            "Dockerfile.*",
            "*.dockerfile",
            "Containerfile",
        ],
        &[
            (
                "Construir imagen",
                "docker build -f {path} -t {tag} {dir}",
                ROOT,
            ),
            ("Ejecutar imagen", "docker run --rm -it {tag}", ROOT),
        ],
    ),
    (
        "npm",
        "package.json",
        &["package.json"],
        &[
            ("npm install", "npm install", DIR),
            ("npm run dev", "npm run dev", DIR),
            ("npm run build", "npm run build", DIR),
            ("npm start", "npm start", DIR),
            ("npm test", "npm test", DIR),
        ],
    ),
    (
        "cargo",
        "Cargo",
        &["Cargo.toml"],
        &[
            ("cargo build", "cargo build", DIR),
            ("cargo run", "cargo run", DIR),
            ("cargo test", "cargo test", DIR),
            ("cargo check", "cargo check", DIR),
        ],
    ),
    (
        "go",
        "Go",
        &["go.mod"],
        &[
            ("go run .", "go run .", DIR),
            ("go build ./...", "go build ./...", DIR),
            ("go test ./...", "go test ./...", DIR),
        ],
    ),
    (
        "dotnet",
        ".NET",
        &["*.csproj", "*.fsproj", "*.sln", "*.slnx"],
        &[
            ("dotnet build", "dotnet build {path}", ROOT),
            ("dotnet run", "dotnet run --project {path}", ROOT),
            ("dotnet test", "dotnet test {path}", ROOT),
        ],
    ),
    (
        "make",
        "Makefile",
        &["Makefile", "makefile", "GNUmakefile", "*.mk"],
        &[("make", "make -f {name}", DIR)],
    ),
    (
        "just",
        "justfile",
        &["justfile", ".justfile"],
        &[("just", "just", DIR), ("just --list", "just --list", DIR)],
    ),
    (
        "pip-requirements",
        "requirements.txt",
        &["requirements*.txt"],
        &[("pip install -r", "pip install -r {path}", ROOT)],
    ),
    (
        "powershell",
        "PowerShell",
        &["*.ps1"],
        &[("Ejecutar con pwsh", "pwsh -NoLogo -File {path}", DIR)],
    ),
    (
        "shell",
        "Shell",
        &["*.sh", "*.bash"],
        &[("Ejecutar con bash", "bash {path}", DIR)],
    ),
    (
        "python",
        "Python",
        &["*.py"],
        &[("Ejecutar con python", "python {path}", DIR)],
    ),
    (
        "node",
        "Node.js",
        &["*.js", "*.mjs", "*.cjs"],
        &[("Ejecutar con node", "node {path}", DIR)],
    ),
    (
        "batch",
        "Batch",
        &["*.cmd", "*.bat"],
        &[("Ejecutar", "cmd /c {path}", DIR)],
    ),
];

/// Reglas integradas como [`FileRule`], para mostrarlas o duplicarlas.
pub fn builtin_rules() -> Vec<FileRule> {
    BUILTIN
        .iter()
        .map(|(id, name, patterns, actions)| FileRule {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            patterns: patterns
                .iter()
                .map(|pattern| (*pattern).to_owned())
                .collect(),
            actions: actions
                .iter()
                .enumerate()
                .map(|(index, (label, command, cwd))| FileAction {
                    label: (*label).to_owned(),
                    command: (*command).to_owned(),
                    cwd: *cwd,
                    default: index == 0,
                })
                .collect(),
        })
        .collect()
}

/// Reglas activas, compiladas y en orden de prioridad.
#[derive(Clone, Debug, Default)]
pub struct RuleSet {
    rules: Vec<(PatternSet, FileRule, bool)>,
}

impl RuleSet {
    /// Reglas del usuario seguidas de las integradas si están activas.
    pub fn from_config(files: &FilesConfig) -> Self {
        let user = files.rules.iter().cloned().map(|rule| (rule, false));
        let builtin = files
            .builtin_rules
            .then(builtin_rules)
            .unwrap_or_default()
            .into_iter()
            .map(|rule| (rule, true));
        Self {
            rules: user
                .chain(builtin)
                .map(|(rule, builtin)| (PatternSet::new(&rule.patterns), rule, builtin))
                .collect(),
        }
    }

    /// Primera regla que abarca el archivo `rel` (ruta relativa con `/`).
    pub fn find(&self, rel: &str) -> Option<&FileRule> {
        let name = crate::entry::name_of(rel);
        self.rules
            .iter()
            .find(|(patterns, _, _)| patterns.matches(name, rel))
            .map(|(_, rule, _)| rule)
    }

    /// ¿La regla con este id es integrada?
    pub fn is_builtin(&self, id: &str) -> bool {
        self.rules
            .iter()
            .any(|(_, rule, builtin)| *builtin && rule.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> FilesConfig {
        FilesConfig::default()
    }

    #[test]
    fn builtin_rules_are_valid_config() {
        let mut config = axf_config::Config::default();
        config.files.rules = builtin_rules();
        config
            .validate()
            .expect("las reglas integradas son válidas");
        let mut ids: Vec<_> = BUILTIN.iter().map(|(id, ..)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BUILTIN.len(), "ids repetidos");
    }

    #[test]
    fn compose_and_dockerfile_are_recognized() {
        let rules = RuleSet::from_config(&defaults());
        let compose = rules
            .find("deploy/docker-compose.prod.yml")
            .expect("compose");
        assert_eq!(compose.id, "docker-compose");
        assert_eq!(
            compose
                .default_action()
                .map(|action| action.command.as_str()),
            Some("docker compose -f {path} up -d")
        );
        assert_eq!(
            rules.find("compose.yaml").map(|r| r.id.as_str()),
            Some("docker-compose")
        );
        assert_eq!(
            rules.find("Dockerfile").map(|r| r.id.as_str()),
            Some("dockerfile")
        );
        assert_eq!(
            rules.find("api/Dockerfile.dev").map(|r| r.id.as_str()),
            Some("dockerfile")
        );
        assert!(rules.find("README.md").is_none());
        assert!(rules.is_builtin("dockerfile"));
    }

    #[test]
    fn user_rules_take_precedence_and_builtins_can_be_disabled() {
        let mut files = defaults();
        files.rules = vec![FileRule {
            id: "mi-compose".into(),
            name: "Mi compose".into(),
            patterns: vec!["docker-compose.yml".into()],
            actions: vec![FileAction {
                label: "Arriba".into(),
                command: "make up".into(),
                cwd: ActionCwd::Root,
                default: false,
            }],
        }];
        let rules = RuleSet::from_config(&files);
        assert_eq!(
            rules.find("docker-compose.yml").map(|r| r.id.as_str()),
            Some("mi-compose")
        );
        assert!(!rules.is_builtin("mi-compose"));
        assert_eq!(
            rules.find("docker-compose.dev.yml").map(|r| r.id.as_str()),
            Some("docker-compose")
        );

        files.builtin_rules = false;
        let rules = RuleSet::from_config(&files);
        assert!(rules.find("Cargo.toml").is_none());
    }
}
