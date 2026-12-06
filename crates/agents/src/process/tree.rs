//! Árbol de procesos y matcher puro de agentes.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::{ProcessInfo, stem};
use crate::kind::AgentKind;
use crate::registry::{AgentRegistry, AgentSpec};

/// Runtimes cuyo argv se inspecciona en busca de un CLI de agente. Cualquier
/// otro proceso (`cmd /C claude`, `code.exe`) solo cuenta por su nombre.
const SCRIPT_RUNTIMES: &[&str] = &["node", "bun", "deno", "python", "python3"];

/// Ayudantes de consola que Windows cuelga de la shell sin que el usuario
/// haya lanzado nada: no cuentan como proceso en ejecución.
const CONSOLE_HELPERS: &[&str] = &["conhost", "openconsole"];

/// Conjunto de procesos de un escaneo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessSnapshot {
    /// Procesos en cualquier orden; el matcher no depende del orden.
    pub processes: Vec<ProcessInfo>,
}

/// Agente detectado dentro de un árbol de procesos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedAgent {
    /// Definición del agente.
    pub spec: Arc<AgentSpec>,
    /// PID del proceso más cercano al shell.
    pub pid: u32,
    /// Línea de comandos del proceso (puede traer `--resume <id>`).
    pub argv: Vec<String>,
    /// Momento en que arrancó el proceso, si se conoce.
    pub start_time: Option<std::time::SystemTime>,
    /// Directorio de trabajo del proceso, si se conoce.
    pub cwd: Option<String>,
}

impl DetectedAgent {
    /// Id del agente.
    pub fn kind(&self) -> &AgentKind {
        &self.spec.id
    }
}

impl ProcessSnapshot {
    /// Construye un snapshot desde una lista de procesos.
    pub fn new(processes: Vec<ProcessInfo>) -> Self {
        Self { processes }
    }

    /// Índice padre → hijos para consultar varias raíces con un solo pase.
    pub fn tree(&self) -> ProcessTree<'_> {
        ProcessTree::new(self)
    }

    /// Agentes del subárbol de `root`. Atajo de `tree().agents_for(..)`.
    pub fn agents_for(&self, root: u32, registry: &AgentRegistry) -> Vec<DetectedAgent> {
        self.tree().agents_for(root, registry)
    }
}

/// Vista indexada de un [`ProcessSnapshot`].
#[derive(Debug)]
pub struct ProcessTree<'a> {
    by_pid: HashMap<u32, &'a ProcessInfo>,
    children: HashMap<u32, Vec<&'a ProcessInfo>>,
}

impl<'a> ProcessTree<'a> {
    fn new(snapshot: &'a ProcessSnapshot) -> Self {
        let mut by_pid = HashMap::with_capacity(snapshot.processes.len());
        let mut children: HashMap<u32, Vec<&ProcessInfo>> = HashMap::new();
        for process in &snapshot.processes {
            by_pid.insert(process.pid, process);
            if let Some(parent) = process.parent.filter(|parent| *parent != process.pid) {
                children.entry(parent).or_default().push(process);
            }
        }
        for list in children.values_mut() {
            list.sort_by_key(|process| process.pid);
        }
        Self { by_pid, children }
    }

    /// Agentes del subárbol de `root` (incluido), del más cercano al shell
    /// hacia abajo.
    ///
    /// Un agente detectado poda su propio subárbol: sus ayudantes y runtimes
    /// hijos no generan sesiones duplicadas. Se admiten varias sesiones por
    /// pestaña, también del mismo tipo, cuando son ramas distintas.
    pub fn agents_for(&self, root: u32, registry: &AgentRegistry) -> Vec<DetectedAgent> {
        let Some(first) = self.by_pid.get(&root) else {
            return Vec::new();
        };
        let mut queue = VecDeque::from([*first]);
        let mut seen = std::collections::HashSet::from([root]);
        let mut agents = Vec::new();
        while let Some(process) = queue.pop_front() {
            if let Some(spec) = classify(registry, process) {
                agents.push(DetectedAgent {
                    spec: Arc::clone(spec),
                    pid: process.pid,
                    argv: process.argv.clone(),
                    start_time: process.start_time,
                    cwd: process.cwd.clone(),
                });
                continue;
            }
            if let Some(list) = self.children.get(&process.pid) {
                // `seen` corta ciclos de PIDs reciclados.
                queue.extend(list.iter().copied().filter(|child| seen.insert(child.pid)));
            }
        }
        agents
    }

    /// Descendientes de `root` (sin incluirlo), en anchura. Sirve para ver
    /// qué lanzó la shell de una pestaña (p. ej. el CLI de contenedores).
    pub fn descendants(&self, root: u32) -> Vec<&'a ProcessInfo> {
        let mut result = Vec::new();
        let mut queue = VecDeque::from([root]);
        let mut seen = std::collections::HashSet::from([root]);
        while let Some(pid) = queue.pop_front() {
            for child in self.children.get(&pid).into_iter().flatten() {
                // `seen` corta ciclos de PIDs reciclados.
                if seen.insert(child.pid) {
                    result.push(*child);
                    queue.push_back(child.pid);
                }
            }
        }
        result
    }

    /// `true` si `root` tiene algún hijo que no sea un ayudante de consola:
    /// la shell está ejecutando un programa en lugar de esperar en el prompt.
    pub fn has_children(&self, root: u32) -> bool {
        self.children.get(&root).is_some_and(|list| {
            list.iter()
                .any(|child| !CONSOLE_HELPERS.contains(&stem(&child.name).as_str()))
        })
    }
}

/// Clasifica un proceso como agente, sin aceptar nombres parecidos.
pub(crate) fn classify<'r>(
    registry: &'r AgentRegistry,
    process: &ProcessInfo,
) -> Option<&'r Arc<AgentSpec>> {
    let name = stem(&process.name);
    if registry.is_helper(&name) {
        return None;
    }
    if let Some(spec) = by_binary(registry, &name) {
        return Some(spec);
    }
    if !SCRIPT_RUNTIMES.contains(&name.as_str()) {
        return None;
    }

    // `node .../bin/opencode` o `python -m aider`: el primer argumento que no
    // es una opción se compara exactamente con los binarios.
    let arguments = process.argv.get(1..).unwrap_or_default();
    if let Some(script) = arguments.iter().find(|argument| !argument.starts_with('-')) {
        let script = stem(script);
        if !registry.is_helper(&script)
            && let Some(spec) = by_binary(registry, &script)
        {
            return Some(spec);
        }
    }
    // `node .../node_modules/@anthropic-ai/claude-code/cli.js`.
    let normalized: Vec<String> = arguments
        .iter()
        .map(|argument| argument.replace('\\', "/").to_ascii_lowercase())
        .collect();
    registry.specs().iter().find(|spec| {
        spec.script_markers.iter().any(|marker| {
            normalized
                .iter()
                .any(|argument| contains_marker(argument, marker))
        })
    })
}

fn by_binary<'r>(registry: &'r AgentRegistry, name: &str) -> Option<&'r Arc<AgentSpec>> {
    registry
        .specs()
        .iter()
        .find(|spec| spec.binaries.iter().any(|binary| binary == name))
}

/// `marker` aparece como segmento(s) completo(s) de ruta: `@openai/codex` no
/// coincide con `@openai/codex-tools` ni con `x@openai/codex`.
fn contains_marker(argument: &str, marker: &str) -> bool {
    if marker.is_empty() {
        return false;
    }
    argument.match_indices(marker).any(|(start, _)| {
        let end = start + marker.len();
        let before = argument[..start].chars().next_back();
        let after = argument[end..].chars().next();
        before.is_none_or(|character| matches!(character, '/' | '"' | '\'' | '=' | ' '))
            && after.is_none_or(|character| matches!(character, '/' | '@' | '"' | '\'' | ' '))
    })
}

#[cfg(test)]
mod tests;
