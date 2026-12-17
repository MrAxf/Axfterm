//! `axf`: maneja Axfterm desde una de sus terminales.
//!
//! Es un binario de consola aparte porque `axfterm.exe` es de subsistema
//! gráfico: una shell interactiva no esperaría a que terminara.
//!
//! - [`args`]: órdenes y opciones.
//! - [`run`]: traduce cada orden a peticiones y esperas.
//! - [`wait`]: cuándo termina una espera (puro).
//! - [`output`]: texto, JSON y códigos de salida.

mod args;
mod output;
mod run;
mod wait;

use std::process::ExitCode;

use clap::Parser as _;

fn main() -> ExitCode {
    let cli = args::Cli::parse();
    match run::run(cli.command) {
        Ok(answer) => output::success(&answer, cli.json),
        Err(error) => output::failure(&error, cli.json),
    }
}
