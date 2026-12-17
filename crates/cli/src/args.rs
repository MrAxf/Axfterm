//! Órdenes y opciones de `axf`.

use axf_control::{AgentStatus, Key};
use clap::{Args, Parser, Subcommand, ValueEnum};

/// Maneja Axfterm desde una de sus terminales.
///
/// Solo funciona en terminales abiertas por Axfterm (AXFTERM_ENV=1). Los ids
/// de terminal son `t12`; un proyecto se nombra por id (`p3`), nombre o ruta.
#[derive(Debug, Parser)]
#[command(name = "axf", version, arg_required_else_help = true)]
pub(crate) struct Cli {
    /// Salida en JSON (los errores, por stderr).
    #[arg(long, global = true)]
    pub(crate) json: bool,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Versión de Axfterm y terminal y proyecto propios.
    Status,
    /// Proyectos.
    #[command(subcommand)]
    Project(ProjectCommand),
    /// Terminales.
    #[command(subcommand)]
    Terminal(TerminalCommand),
    /// Agentes de IA.
    #[command(subcommand)]
    Agent(AgentCommand),
}

#[derive(Debug, Subcommand)]
pub(crate) enum ProjectCommand {
    /// Lista los proyectos.
    List,
}

#[derive(Debug, Subcommand)]
pub(crate) enum TerminalCommand {
    /// Lista las terminales con su estado.
    List {
        /// Solo las de este proyecto.
        #[arg(long)]
        project: Option<String>,
    },
    /// Estado de una terminal (por defecto, la propia).
    Get { id: Option<String> },
    /// Trae una terminal al frente.
    Open { id: String },
    /// Crea una terminal en segundo plano y muestra su id.
    New {
        #[command(flatten)]
        place: Place,
        /// Perfil por id o nombre (por defecto, el del proyecto).
        #[arg(long)]
        profile: Option<String>,
        /// Comando que se ejecuta al arrancar.
        #[arg(long, value_name = "COMANDO")]
        run: Option<String>,
    },
    /// Escribe un comando en una terminal y pulsa Enter.
    Run {
        id: String,
        /// Una sola línea, entre comillas.
        #[arg(value_name = "COMANDO")]
        command: String,
    },
    /// Escribe texto y pulsa teclas, sin Enter implícito.
    #[command(group = clap::ArgGroup::new("input").required(true).multiple(true))]
    Send {
        id: String,
        /// Texto; va antes que las teclas.
        #[arg(long, group = "input", allow_hyphen_values = true)]
        text: Option<String>,
        /// Tecla; se puede repetir.
        #[arg(long = "key", group = "input", value_enum)]
        keys: Vec<KeyArg>,
    },
    /// Texto de una terminal (por defecto, la pantalla de la propia).
    Read {
        id: Option<String>,
        /// Últimas líneas, con historial.
        #[arg(long, value_name = "N")]
        lines: Option<usize>,
    },
    /// Espera a que aparezca un texto o a que acabe lo que está en marcha.
    #[command(group = clap::ArgGroup::new("until").required(true))]
    Wait {
        id: String,
        /// Texto que debe aparecer; vale también el que ya estaba.
        #[arg(long = "match", group = "until", value_name = "TEXTO")]
        pattern: Option<String>,
        /// Hasta que la shell no ejecute nada y no haya salida.
        #[arg(long, group = "until")]
        idle: bool,
        /// Segundos de espera.
        #[arg(long, default_value_t = 60, value_name = "S")]
        timeout: u64,
    },
    /// Cierra una terminal.
    Close {
        id: String,
        /// Aunque tenga algo en marcha o sea la propia.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum AgentCommand {
    /// Agentes que se pueden lanzar.
    Kinds,
    /// Lista las terminales con agente y su estado.
    List {
        /// Solo las de este proyecto.
        #[arg(long)]
        project: Option<String>,
    },
    /// Estado del agente de una terminal.
    Get { id: String },
    /// Crea una terminal con un agente, en segundo plano.
    Start {
        /// Agente (`claude-code`, `codex`…); ver `axf agent kinds`.
        kind: String,
        #[command(flatten)]
        place: Place,
        /// Primer prompt.
        #[arg(long, conflicts_with = "prompt_file", allow_hyphen_values = true)]
        prompt: Option<String>,
        /// Archivo con el primer prompt; `-` es la entrada estándar.
        #[arg(long, value_name = "ARCHIVO")]
        prompt_file: Option<String>,
        /// Espera a que termine el turno.
        #[arg(long)]
        wait: bool,
        /// Segundos de espera con --wait.
        #[arg(long, default_value_t = 600, value_name = "S", requires = "wait")]
        timeout: u64,
    },
    /// Envía un prompt a un agente en marcha.
    #[command(group = clap::ArgGroup::new("source").required(true))]
    Prompt {
        id: String,
        #[arg(group = "source", value_name = "TEXTO")]
        text: Option<String>,
        /// Archivo con el prompt; `-` es la entrada estándar.
        #[arg(long, group = "source", value_name = "ARCHIVO")]
        file: Option<String>,
        /// Espera a que termine el turno.
        #[arg(long)]
        wait: bool,
        /// Segundos de espera con --wait.
        #[arg(long, default_value_t = 600, value_name = "S", requires = "wait")]
        timeout: u64,
    },
    /// Espera a que un agente deje de trabajar.
    Wait {
        id: String,
        /// Estado que se espera; se puede repetir (por defecto, todos menos
        /// `working`).
        #[arg(long, value_enum)]
        until: Vec<StatusArg>,
        /// Segundos de espera.
        #[arg(long, default_value_t = 600, value_name = "S")]
        timeout: u64,
    },
}

/// Dónde se crea algo.
#[derive(Debug, Args)]
pub(crate) struct Place {
    /// Proyecto por id, nombre o ruta (por defecto, el propio).
    #[arg(long)]
    pub(crate) project: Option<String>,
    /// Directorio inicial (por defecto, la raíz del proyecto).
    #[arg(long, value_name = "DIR")]
    pub(crate) cwd: Option<String>,
    /// Nombre de la pestaña.
    #[arg(long)]
    pub(crate) title: Option<String>,
    /// Traerla al frente.
    #[arg(long)]
    pub(crate) focus: bool,
}

/// Genera un `ValueEnum` que se traduce al tipo del protocolo.
macro_rules! value_arg {
    ($(#[$meta:meta])* $name:ident => $target:ident { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
        pub(crate) enum $name {
            $($variant),+
        }

        impl From<$name> for $target {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => Self::$variant),+
                }
            }
        }
    };
}

value_arg! {
    /// Estado de un agente.
    StatusArg => AgentStatus { Idle, Working, Attention, Finished, Error, Stopped }
}

value_arg! {
    /// Tecla de `terminal send`.
    KeyArg => Key {
        Enter, Esc, Tab, ShiftTab, Space, Backspace, Delete, Up, Down, Left, Right,
        Home, End, PageUp, PageDown, CtrlC, CtrlD, CtrlL, CtrlU, CtrlZ,
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    fn parse(line: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("axf").chain(line.iter().copied()))
    }

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn json_goes_anywhere() {
        let cli = parse(&["terminal", "run", "t1", "npm test -- --all", "--json"]).expect("válido");
        assert!(cli.json);
        assert!(matches!(
            cli.command,
            Command::Terminal(TerminalCommand::Run { command, .. }) if command == "npm test -- --all"
        ));
        assert!(parse(&["--json", "status"]).expect("válido").json);
    }

    #[test]
    fn exclusive_or_missing_inputs_are_usage_errors() {
        for line in [
            &["terminal", "send", "t1"][..],
            &["terminal", "wait", "t1"],
            &["terminal", "wait", "t1", "--idle", "--match", "x"],
            &["agent", "prompt", "t1"],
            &["agent", "prompt", "t1", "hola", "--file", "-"],
            &[
                "agent",
                "start",
                "claude",
                "--prompt",
                "a",
                "--prompt-file",
                "b",
            ],
            &["agent", "prompt", "t1", "hola", "--timeout", "5"],
        ] {
            let code = parse(line).map(|_| ()).map_err(|error| error.exit_code());
            assert_eq!(code, Err(2), "{line:?}");
        }
    }

    #[test]
    fn text_and_several_keys_go_together() {
        let line = [
            "terminal", "send", "t1", "--text", "y", "--key", "ctrl-c", "--key", "enter",
        ];
        assert!(matches!(
            parse(&line).expect("válido").command,
            Command::Terminal(TerminalCommand::Send { keys, .. })
                if keys == [KeyArg::CtrlC, KeyArg::Enter]
        ));
    }
}
