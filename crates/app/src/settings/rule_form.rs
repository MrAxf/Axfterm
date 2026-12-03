//! Formulario de una regla de apertura en texto plano, sin GPUI.
//!
//! Los patrones se escriben separados por comas y las acciones una por línea:
//!
//! ```text
//! * Levantar | docker compose -f {path} up -d
//! Logs | docker compose -f {path} logs -f | carpeta
//! ```
//!
//! `*` marca la predeterminada y el tercer campo opcional elige el
//! directorio de trabajo (`raíz`, por defecto, o `carpeta` del archivo).

use axf_config::{ActionCwd, FileAction, FileRule};

/// Datos de una regla en edición.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RuleForm {
    pub(crate) name: String,
    pub(crate) patterns: String,
    pub(crate) actions: String,
}

impl RuleForm {
    /// Formulario con los datos de una regla.
    pub(crate) fn from_rule(rule: &FileRule) -> Self {
        Self {
            name: rule.name.clone(),
            patterns: rule.patterns.join(", "),
            actions: format_actions(&rule.actions),
        }
    }
}

/// `"a, b ,, c"` → `["a", "b", "c"]`.
pub(crate) fn parse_patterns(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Una acción por línea; las líneas vacías se ignoran.
pub(crate) fn parse_actions(text: &str) -> Result<Vec<FileAction>, String> {
    let mut actions = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (default, line) = match line.strip_prefix('*') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, line),
        };
        let Some((label, rest)) = line.split_once('|') else {
            return Err(format!("Línea {}: usa «Etiqueta | comando».", number + 1));
        };
        let label = label.trim();
        if label.is_empty() {
            return Err(format!("Línea {}: falta la etiqueta.", number + 1));
        }
        // El último campo es el directorio solo si es una palabra conocida:
        // así un comando puede llevar tuberías.
        let (command, cwd) = match rest.rsplit_once('|') {
            Some((command, tail)) => match cwd_keyword(tail) {
                Some(cwd) => (command.trim(), cwd),
                None => (rest.trim(), ActionCwd::Root),
            },
            None => (rest.trim(), ActionCwd::Root),
        };
        if command.is_empty() {
            return Err(format!("Línea {}: falta el comando.", number + 1));
        }
        actions.push(FileAction {
            label: label.to_owned(),
            command: command.to_owned(),
            cwd,
            default,
        });
    }
    if actions.is_empty() {
        return Err("Añade al menos una acción.".into());
    }
    if actions.iter().filter(|action| action.default).count() > 1 {
        return Err("Solo una acción puede llevar «*».".into());
    }
    Ok(actions)
}

fn cwd_keyword(text: &str) -> Option<ActionCwd> {
    match text.trim().to_lowercase().as_str() {
        "raíz" | "raiz" | "root" => Some(ActionCwd::Root),
        "carpeta" | "file_dir" | "dir" => Some(ActionCwd::FileDir),
        _ => None,
    }
}

/// Inverso de [`parse_actions`].
pub(crate) fn format_actions(actions: &[FileAction]) -> String {
    actions
        .iter()
        .map(|action| {
            let mut line = String::new();
            if action.default {
                line.push_str("* ");
            }
            line.push_str(&action.label);
            line.push_str(" | ");
            line.push_str(&action.command);
            if action.cwd == ActionCwd::FileDir {
                line.push_str(" | carpeta");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_round_trip() {
        let text = "* Levantar | docker compose -f {path} up -d\nLogs | docker compose -f {path} logs -f | carpeta";
        let actions = parse_actions(text).expect("válidas");
        assert_eq!(actions.len(), 2);
        assert!(actions[0].default);
        assert_eq!(actions[0].cwd, ActionCwd::Root);
        assert_eq!(actions[1].cwd, ActionCwd::FileDir);
        assert_eq!(format_actions(&actions), text);
    }

    #[test]
    fn commands_may_contain_pipes() {
        let actions = parse_actions("Ver | cat {path} | raíz").expect("válida");
        assert_eq!(actions[0].command, "cat {path}");
        let actions = parse_actions("Buscar | cat {path} | grep x").expect("válida");
        assert_eq!(actions[0].command, "cat {path} | grep x");
        assert_eq!(format_actions(&actions), "Buscar | cat {path} | grep x");
    }

    #[test]
    fn invalid_lines_are_reported() {
        assert!(parse_actions("").is_err());
        assert!(parse_actions("solo etiqueta").is_err());
        assert!(parse_actions("| comando").is_err());
        assert!(parse_actions("A |  | carpeta").is_err());
        assert!(parse_actions("* A | x\n* B | y").is_err());
    }

    #[test]
    fn patterns_are_split_and_trimmed() {
        assert_eq!(
            parse_patterns("docker-compose*.yml,  compose.yaml ,,"),
            vec!["docker-compose*.yml", "compose.yaml"]
        );
    }
}
