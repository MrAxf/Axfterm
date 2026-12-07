//! Limpieza del historial antes de guardarlo y rescate del texto sin enviar.
//!
//! Sin integración de shell no hay marcas de prompt: todo son heurísticas
//! sobre el texto de la instantánea, guiadas por tablas.
//!
//! - Sin agente: si la fila del cursor es un prompt, lo escrito tras él es el
//!   texto pendiente y la fila se quita (el shell nuevo pinta su prompt).
//! - Con agente: el texto pendiente sale de la fila de entrada de su TUI y el
//!   historial se corta en la línea que lanzó el agente, porque al reanudarse
//!   vuelve a pintar su conversación y sus restos solo estorban. Si esa línea
//!   ya no está (la TUI borró el historial con `CSI 3 J` y reimprimió la
//!   conversación, o el tope de bytes la descartó), todo lo que queda es de
//!   la TUI y se descarta entero.

use axf_agents::AgentSpec;
use axf_core::TerminalSnapshot;

/// Finales de prompt habituales (pwsh/cmd, bash, root, zsh, starship…).
const PROMPT_ENDS: &[&str] = &["> ", "$ ", "# ", "% ", "❯ ", "λ ", "➜ "];
/// Longitud máxima del prompt antes de su final: más larga ya no parece un
/// prompt sino salida de un programa.
const MAX_PROMPT_CHARS: usize = 240;
/// Bordes laterales de las cajas de entrada de las TUIs.
const BOX_SIDES: &[char] = &['│', '┃', '║', '▌', '▐'];
/// Caracteres de las reglas y esquinas que cierran una caja de entrada.
const BOX_RULES: &[char] = &[
    '─', '━', '═', '╭', '╮', '╰', '╯', '┌', '┐', '└', '┘', '┏', '┓', '┗', '┛', '╔', '╗', '╚', '╝',
    '▔', '▁', '│', '┃', '║',
];
/// Extensiones de ejecutable que se ignoran al comparar el comando.
const EXECUTABLE_SUFFIXES: &[&str] = &[".exe", ".cmd", ".bat", ".ps1"];

/// Agente abierto en la terminal al cerrar.
#[derive(Debug)]
pub(crate) struct AgentContext<'a> {
    /// Definición del agente.
    pub(crate) spec: &'a AgentSpec,
    /// Comandos con los que pudo lanzarse (override del perfil, línea que
    /// escribió Axfterm…), además de sus binarios.
    pub(crate) commands: Vec<String>,
}

/// Resultado de la limpieza.
#[derive(Debug)]
pub(crate) struct Cleaned {
    /// Historial que se guarda.
    pub(crate) snapshot: TerminalSnapshot,
    /// Texto que el usuario dejó sin enviar.
    pub(crate) pending_input: Option<String>,
}

/// Limpia la instantánea y rescata el texto pendiente.
pub(crate) fn clean(mut snapshot: TerminalSnapshot, agent: Option<&AgentContext<'_>>) -> Cleaned {
    let pending_input = match agent {
        Some(agent) => {
            let input = agent_input(snapshot.screen_lines(), &agent.spec.input_markers);
            cut_agent(&mut snapshot, agent);
            input
        }
        None => shell_input(&mut snapshot),
    };
    Cleaned {
        snapshot,
        pending_input: pending_input.filter(|input| !input.trim().is_empty()),
    }
}

/// Texto tras el prompt de la fila del cursor; quita esa fila (y lo que haya
/// debajo, como la lista de predicciones de PSReadLine).
fn shell_input(snapshot: &mut TerminalSnapshot) -> Option<String> {
    let line = snapshot.cursor_line()?;
    let typed = snapshot.typed_text(line)?;
    let input = split_prompt(&typed)?;
    snapshot.truncate_at_line(line);
    Some(input.trim_end().to_owned())
}

/// Si `line` empieza por un prompt, lo que sigue a él.
pub(crate) fn split_prompt(line: &str) -> Option<&str> {
    let line = line.trim_end();
    let earliest = PROMPT_ENDS
        .iter()
        .filter_map(|end| line.find(end).map(|index| (index, index + end.len())))
        .min_by_key(|(index, _)| *index);
    if let Some((index, after)) = earliest
        && line[..index].chars().count() <= MAX_PROMPT_CHARS
    {
        return Some(&line[after..]);
    }
    // Prompt sin nada escrito: el espacio final ya se recortó.
    let bare = PROMPT_ENDS.iter().any(|end| line.ends_with(end.trim_end()));
    (bare && line.chars().count() <= MAX_PROMPT_CHARS + 1).then_some("")
}

/// Texto de la fila de entrada del agente, buscada de abajo arriba en la
/// pantalla visible, con sus filas de continuación.
pub(crate) fn agent_input(screen: &[String], markers: &[String]) -> Option<String> {
    if markers.is_empty() {
        return None;
    }
    let (row, first) = screen.iter().enumerate().rev().find_map(|(index, line)| {
        let content = strip_box(line);
        markers.iter().find_map(|marker| {
            let rest = content.strip_prefix(marker.as_str())?;
            (rest.is_empty() || rest.starts_with(' ')).then(|| (index, rest.trim().to_owned()))
        })
    })?;
    if first.is_empty() {
        return None;
    }
    let mut lines = vec![first];
    for line in &screen[row + 1..] {
        if is_rule(line) {
            break;
        }
        let content = strip_box(line);
        if content.is_empty() {
            break;
        }
        lines.push(content.to_owned());
    }
    Some(lines.join("\n"))
}

/// Corta el historial en la línea que lanzó el agente o, si no aparece, lo
/// vacía: sin esa línea no hay forma de separar la salida previa del shell de
/// los restos de la TUI (modo clásico de Claude Code, que redibuja en la
/// pantalla principal).
fn cut_agent(snapshot: &mut TerminalSnapshot, agent: &AgentContext<'_>) {
    let lines = snapshot.lines_text();
    if lines.is_empty() {
        return;
    }
    let names = invocation_names(agent);
    let from = snapshot
        .cursor_line()
        .unwrap_or(lines.len() - 1)
        .min(lines.len() - 1);
    let invocation = (0..=from).rev().find(|index| {
        split_prompt(&lines[*index]).is_some_and(|input| invokes(input, &names, &agent.commands))
    });
    snapshot.truncate_at_line(invocation.unwrap_or(0));
}

/// Nombres de ejecutable que delatan el agente, en minúsculas.
fn invocation_names(agent: &AgentContext<'_>) -> Vec<String> {
    let mut names: Vec<String> = agent.spec.binaries.clone();
    for command in agent
        .commands
        .iter()
        .map(String::as_str)
        .chain([agent.spec.command.as_str()])
    {
        if let Some(name) = command.split_whitespace().next().map(program_name) {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    names
}

/// `true` si `input` (lo escrito tras el prompt) lanza el agente.
fn invokes(input: &str, names: &[String], commands: &[String]) -> bool {
    let input = input.trim();
    if input.is_empty() {
        return false;
    }
    if commands
        .iter()
        .any(|command| !command.trim().is_empty() && input.starts_with(command.trim()))
    {
        return true;
    }
    let mut tokens = input.split_whitespace();
    let mut first = tokens.next().unwrap_or_default();
    // Operador de llamada de PowerShell: `& "C:\...\claude.exe"`.
    if first == "&" {
        first = tokens.next().unwrap_or_default();
    }
    let name = program_name(first);
    names.contains(&name)
}

/// Nombre base en minúsculas, sin comillas, ruta ni extensión ejecutable.
fn program_name(token: &str) -> String {
    let token = token.trim_matches(['"', '\'', '&']);
    let base = token.rsplit(['\\', '/']).next().unwrap_or(token);
    let lower = base.to_lowercase();
    EXECUTABLE_SUFFIXES
        .iter()
        .find_map(|suffix| lower.strip_suffix(suffix))
        .map_or_else(|| lower.clone(), str::to_owned)
}

/// Contenido de una fila sin bordes laterales de caja ni espacios.
fn strip_box(line: &str) -> &str {
    line.trim()
        .trim_start_matches(BOX_SIDES)
        .trim_end_matches(BOX_SIDES)
        .trim()
}

/// `true` si la fila es una regla o borde de caja.
fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|character| BOX_RULES.contains(&character) || character == ' ')
        && trimmed
            .chars()
            .any(|character| !BOX_SIDES.contains(&character))
}

#[cfg(test)]
mod tests;
