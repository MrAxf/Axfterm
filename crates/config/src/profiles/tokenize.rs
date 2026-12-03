//! Tokenizer de la línea `command` de un perfil.
//!
//! Reglas:
//! - Los espacios separan tokens fuera de comillas.
//! - `"..."` y `'...'` agrupan; dentro, `\` solo escapa la comilla activa.
//! - Fuera de eso las barras invertidas son literales (rutas de Windows).
//! - `""` produce un argumento vacío.
//! - No hay expansión de variables ni operadores: `&&`, `|` o `>` son
//!   argumentos normales.

/// Línea ya tokenizada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    /// Ejecutable (primer token).
    pub program: String,
    /// Argumentos en orden.
    pub args: Vec<String>,
}

/// Error al tokenizar `command`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// La línea está vacía.
    #[error("el comando no puede estar vacío")]
    Empty,
    /// Falta el ejecutable.
    #[error("el comando no declara un ejecutable")]
    MissingProgram,
    /// Comilla sin cerrar.
    #[error("comilla {quote} sin cerrar")]
    UnterminatedQuote {
        /// Carácter de la comilla.
        quote: char,
    },
}

/// Tokeniza una línea de comando en ejecutable + argumentos.
pub fn tokenize(command: &str) -> Result<CommandLine, CommandError> {
    if command.trim().is_empty() {
        return Err(CommandError::Empty);
    }
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut characters = command.chars().peekable();

    while let Some(character) = characters.next() {
        match quote {
            Some(active) => {
                if character == '\\' && characters.peek() == Some(&active) {
                    current.push(active);
                    characters.next();
                } else if character == active {
                    quote = None;
                } else {
                    current.push(character);
                }
            }
            None => match character {
                '"' | '\'' => {
                    quote = Some(character);
                    started = true;
                }
                character if character.is_whitespace() => {
                    if started {
                        tokens.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                character => {
                    current.push(character);
                    started = true;
                }
            },
        }
    }

    if let Some(quote) = quote {
        return Err(CommandError::UnterminatedQuote { quote });
    }
    if started {
        tokens.push(current);
    }
    let mut tokens = tokens.into_iter();
    let program = tokens.next().ok_or(CommandError::MissingProgram)?;
    if program.trim().is_empty() {
        return Err(CommandError::MissingProgram);
    }
    Ok(CommandLine {
        program,
        args: tokens.collect(),
    })
}

/// Cita un token para que [`tokenize`] lo devuelva intacto.
pub(crate) fn quote_token(token: &str) -> String {
    if !token.is_empty() && !token.contains([' ', '\t', '"', '\'']) {
        return token.to_owned();
    }
    format!("\"{}\"", token.replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_windows_paths_with_spaces() {
        let line = tokenize(r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#)
            .expect("comando válido");
        assert_eq!(line.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(line.args, vec!["-NoLogo"]);
    }

    #[test]
    fn keeps_backslashes_literal() {
        let line = tokenize(r"C:\tools\shell.exe --path C:\Users\name").expect("válido");
        assert_eq!(line.program, r"C:\tools\shell.exe");
        assert_eq!(line.args, vec!["--path", r"C:\Users\name"]);
    }

    #[test]
    fn escapes_only_its_own_quote() {
        let line = tokenize(r#"cmd "a\"b" 'c\'d' "e\f""#).expect("válido");
        assert_eq!(line.program, "cmd");
        assert_eq!(line.args, vec!["a\"b", "c'd", r"e\f"]);
    }

    #[test]
    fn preserves_empty_arguments() {
        let line = tokenize(r#"cmd "" "" x"#).expect("válido");
        assert_eq!(line.args, vec!["", "", "x"]);
    }

    #[test]
    fn passes_shell_operators_as_arguments() {
        let line = tokenize("cmd /C echo a && echo b | more > out").expect("válido");
        assert_eq!(
            line.args,
            vec![
                "/C", "echo", "a", "&&", "echo", "b", "|", "more", ">", "out"
            ]
        );
    }

    #[test]
    fn invalid_commands_are_rejected() {
        assert_eq!(tokenize("   "), Err(CommandError::Empty));
        assert_eq!(tokenize(r#""" -x"#), Err(CommandError::MissingProgram));
        assert!(matches!(
            tokenize(r#"cmd "sin cerrar"#),
            Err(CommandError::UnterminatedQuote { quote: '"' })
        ));
        assert!(matches!(
            tokenize(r#"cmd 'sin cerrar"#),
            Err(CommandError::UnterminatedQuote { quote: '\'' })
        ));
    }

    #[test]
    fn quoted_tokens_round_trip() {
        for token in [
            r"C:\Program Files\Git\bin\bash.exe",
            "Ubuntu 22.04",
            "a\"b",
            "plain",
        ] {
            let line = tokenize(&format!("prog {}", quote_token(token))).expect("válido");
            assert_eq!(line.args, vec![token.to_owned()]);
        }
    }
}
