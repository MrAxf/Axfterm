use super::*;
use crate::registry::CustomAgentSpec;

fn registry() -> AgentRegistry {
    AgentRegistry::default()
}

fn shell(root: u32) -> ProcessInfo {
    ProcessInfo::new(root, Some(1), "pwsh.exe", ["pwsh.exe"])
}

/// `(id, pid)` de cada agente, para comparar sin el `AgentSpec` entero.
fn found(processes: Vec<ProcessInfo>, root: u32, registry: &AgentRegistry) -> Vec<(String, u32)> {
    ProcessSnapshot::new(processes)
        .agents_for(root, registry)
        .into_iter()
        .map(|agent| (agent.kind().as_str().to_owned(), agent.pid))
        .collect()
}

fn pair(id: &str, pid: u32) -> (String, u32) {
    (id.to_owned(), pid)
}

#[test]
fn detects_opencode_and_its_alias_next_to_the_shell() {
    let processes = vec![
        shell(100),
        ProcessInfo::new(101, Some(100), "opencode.exe", ["opencode.exe"]),
        ProcessInfo::new(102, Some(100), "opencode2.exe", ["opencode2.exe"]),
    ];
    assert_eq!(
        found(processes, 100, &registry()),
        vec![pair("opencode", 101), pair("opencode", 102)]
    );
}

#[test]
fn prunes_the_opencode_pty_helper_and_nested_agents() {
    let processes = vec![
        shell(400),
        ProcessInfo::new(401, Some(400), "opencode.exe", ["opencode.exe"]),
        ProcessInfo::new(402, Some(401), "opencode-pty.exe", ["opencode-pty.exe"]),
        ProcessInfo::new(403, Some(401), "opencode.exe", ["opencode.exe"]),
        // Un ayudante suelto nunca cuenta.
        ProcessInfo::new(404, Some(400), "opencode-pty.exe", ["opencode-pty.exe"]),
    ];
    assert_eq!(
        found(processes, 400, &registry()),
        vec![pair("opencode", 401)]
    );
}

#[test]
fn detects_copilot_native_and_prunes_its_runtime() {
    let processes = vec![
        shell(200),
        ProcessInfo::new(201, Some(200), "copilot.exe", ["copilot.exe"]),
        ProcessInfo::new(
            202,
            Some(201),
            "copilot-runtime.exe",
            ["copilot-runtime.exe"],
        ),
    ];
    assert_eq!(
        found(processes, 200, &registry()),
        vec![pair("copilot", 201)]
    );
}

#[test]
fn detects_every_builtin_by_native_binary() {
    let processes = vec![
        shell(10),
        ProcessInfo::new(11, Some(10), "claude.exe", ["claude.exe"]),
        ProcessInfo::new(12, Some(10), "agy", ["agy"]),
        ProcessInfo::new(13, Some(10), "gemini.exe", ["gemini.exe"]),
        ProcessInfo::new(14, Some(10), "codex.exe", ["codex.exe", "--full-auto"]),
        ProcessInfo::new(15, Some(10), "Antigravity.exe", ["Antigravity.exe"]),
    ];
    assert_eq!(
        found(processes, 10, &registry()),
        vec![
            pair("claude-code", 11),
            pair("agy", 12),
            pair("gemini", 13),
            pair("codex", 14),
            pair("agy", 15),
        ]
    );
}

#[test]
fn detects_runtimes_by_script_marker_and_prunes_native_children() {
    let processes = vec![
        shell(300),
        ProcessInfo::new(
            301,
            Some(300),
            "node.exe",
            [
                "node.exe",
                r"C:\Users\u\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js",
            ],
        ),
        ProcessInfo::new(
            302,
            Some(300),
            "node",
            [
                "node",
                "--no-warnings",
                "/usr/lib/node_modules/@google/gemini-cli/dist/index.js",
            ],
        ),
        ProcessInfo::new(
            303,
            Some(300),
            "node.exe",
            [
                "node.exe",
                r"C:\npm\node_modules\@openai\codex\bin\codex.js",
            ],
        ),
        ProcessInfo::new(
            304,
            Some(303),
            "codex-x86_64-pc-windows-msvc.exe",
            ["codex-x86_64-pc-windows-msvc.exe"],
        ),
        ProcessInfo::new(
            305,
            Some(300),
            "bun",
            [
                "bun",
                "/home/u/.bun/install/global/node_modules/@github/copilot/index.js",
            ],
        ),
        ProcessInfo::new(
            306,
            Some(300),
            "node.exe",
            ["node.exe", r"C:\npm\node_modules\opencode-ai\bin\opencode"],
        ),
    ];
    assert_eq!(
        found(processes, 300, &registry()),
        vec![
            pair("claude-code", 301),
            pair("gemini", 302),
            pair("codex", 303),
            pair("copilot", 305),
            pair("opencode", 306),
        ]
    );
}

#[test]
fn detects_runtime_scripts_named_like_a_binary() {
    let processes = vec![
        shell(300),
        ProcessInfo::new(301, Some(300), "deno", ["deno", "/opt/bin/claude"]),
        ProcessInfo::new(
            302,
            Some(300),
            "bun.exe",
            ["bun.exe", "/usr/local/bin/copilot-runtime"],
        ),
    ];
    assert_eq!(
        found(processes, 300, &registry()),
        vec![pair("claude-code", 301), pair("copilot", 302)]
    );
}

#[test]
fn finds_agents_nested_under_intermediate_shells() {
    let processes = vec![
        shell(500),
        ProcessInfo::new(501, Some(500), "cmd.exe", ["cmd.exe", "/C", "claude.cmd"]),
        ProcessInfo::new(
            502,
            Some(501),
            "node.exe",
            [
                "node.exe",
                r"C:\npm\node_modules\@anthropic-ai\claude-code\cli.js",
            ],
        ),
        ProcessInfo::new(503, Some(502), "bash.exe", ["bash.exe", "-c", "npm test"]),
        ProcessInfo::new(504, Some(500), "bash", ["bash"]),
        ProcessInfo::new(505, Some(504), "codex", ["codex"]),
    ];
    assert_eq!(
        found(processes, 500, &registry()),
        vec![pair("claude-code", 502), pair("codex", 505)]
    );
}

#[test]
fn ignores_lookalikes_and_unrelated_runtimes() {
    let processes = vec![
        shell(600),
        ProcessInfo::new(601, Some(600), "my-opencode.exe", ["my-opencode.exe"]),
        ProcessInfo::new(602, Some(600), "cmd.exe", ["cmd.exe", "/C", "claude"]),
        ProcessInfo::new(
            603,
            Some(600),
            "node.exe",
            ["node.exe", "server.js", "claude"],
        ),
        ProcessInfo::new(604, Some(600), "code.exe", ["code.exe"]),
        // `claude` como segmento de una ruta no relacionada.
        ProcessInfo::new(
            605,
            Some(600),
            "node.exe",
            ["node.exe", r"C:\Users\claude\projects\claude-code\app.js"],
        ),
        // Paquete con un nombre que solo empieza igual que el marcador.
        ProcessInfo::new(
            606,
            Some(600),
            "node",
            ["node", "/srv/node_modules/@openai/codex-tools/index.js"],
        ),
        // Marcador en un proceso que no es un runtime conocido.
        ProcessInfo::new(
            607,
            Some(600),
            "electron.exe",
            [
                "electron.exe",
                r"C:\x\node_modules\@anthropic-ai\claude-code\cli.js",
            ],
        ),
        ProcessInfo::new(608, Some(600), "claude-desktop.exe", ["claude-desktop.exe"]),
    ];
    assert!(found(processes, 600, &registry()).is_empty());
}

#[test]
fn a_shell_that_is_itself_an_agent_counts_once() {
    let processes = vec![
        ProcessInfo::new(700, Some(1), "opencode.exe", ["opencode.exe"]),
        ProcessInfo::new(701, Some(700), "node.exe", ["node.exe", "worker.js"]),
    ];
    assert_eq!(
        found(processes, 700, &registry()),
        vec![pair("opencode", 700)]
    );
}

#[test]
fn unknown_root_and_pid_cycles_are_safe() {
    assert!(found(vec![shell(800)], 999, &registry()).is_empty());
    let processes = vec![
        ProcessInfo::new(900, Some(901), "pwsh.exe", ["pwsh.exe"]),
        ProcessInfo::new(901, Some(900), "bash", ["bash"]),
    ];
    assert!(found(processes, 900, &registry()).is_empty());
}

#[test]
fn custom_specs_are_matched_and_can_override_builtins() {
    let registry = AgentRegistry::new(vec![
        CustomAgentSpec {
            id: "aider".into(),
            binaries: vec!["aider.exe".into()],
            script_markers: vec![r"site-packages\aider".into()],
            helpers: vec!["aider-helper".into()],
            ..CustomAgentSpec::default()
        },
        CustomAgentSpec {
            id: "gemini".into(),
            binaries: vec!["gemini-nightly".into()],
            ..CustomAgentSpec::default()
        },
    ]);
    let processes = vec![
        shell(10),
        ProcessInfo::new(11, Some(10), "aider", ["aider"]),
        ProcessInfo::new(
            12,
            Some(10),
            "python3",
            ["python3", "/usr/lib/python3/site-packages/aider/main.py"],
        ),
        ProcessInfo::new(13, Some(10), "python.exe", ["python.exe", "-m", "aider"]),
        ProcessInfo::new(14, Some(10), "aider-helper", ["aider-helper"]),
        ProcessInfo::new(15, Some(10), "gemini-nightly.exe", ["gemini-nightly.exe"]),
        // El override sustituye la fila integrada: `gemini` ya no cuenta.
        ProcessInfo::new(16, Some(10), "gemini.exe", ["gemini.exe"]),
    ];
    assert_eq!(
        found(processes, 10, &registry),
        vec![
            pair("aider", 11),
            pair("aider", 12),
            pair("aider", 13),
            pair("gemini", 15),
        ]
    );
}

#[test]
fn markers_respect_path_segments() {
    assert!(contains_marker(
        "/a/node_modules/@openai/codex/bin.js",
        "@openai/codex"
    ));
    assert!(contains_marker("@openai/codex@0.5.0", "@openai/codex"));
    assert!(!contains_marker(
        "/a/@openai/codex-x/bin.js",
        "@openai/codex"
    ));
    assert!(!contains_marker(
        "/a/x@openai/codex/bin.js",
        "@openai/codex"
    ));
    assert!(!contains_marker("/a", ""));
}

#[test]
fn has_children_ignores_idle_shells_and_console_helpers() {
    let snapshot = ProcessSnapshot::new(vec![
        shell(100),
        shell(200),
        ProcessInfo::new(201, Some(200), "conhost.exe", ["conhost.exe"]),
        shell(300),
        ProcessInfo::new(301, Some(300), "conhost.exe", ["conhost.exe"]),
        ProcessInfo::new(302, Some(300), "node.exe", ["node.exe", "server.js"]),
    ]);
    let tree = snapshot.tree();
    assert!(!tree.has_children(100));
    assert!(!tree.has_children(200));
    assert!(tree.has_children(300));
    assert!(!tree.has_children(999));
}

#[test]
fn descendants_walks_the_whole_subtree() {
    let snapshot = ProcessSnapshot::new(vec![
        shell(100),
        ProcessInfo::new(101, Some(100), "docker.exe", ["docker", "compose", "up"]),
        ProcessInfo::new(
            102,
            Some(101),
            "docker-compose.exe",
            ["docker-compose", "compose", "up"],
        ),
        shell(200),
    ]);
    let tree = snapshot.tree();
    let pids: Vec<u32> = tree
        .descendants(100)
        .iter()
        .map(|process| process.pid)
        .collect();
    assert_eq!(pids, [101, 102]);
    assert!(tree.descendants(200).is_empty());
    assert!(tree.descendants(999).is_empty());
}
