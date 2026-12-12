//! Escáner OSC paralelo al parser VTE.
//!
//! Alacritty ignora las OSC que Axfterm necesita (7, 9, 22, 777, 1337, 7501);
//! este escáner las extrae del mismo flujo de bytes sin alterar el parseo.
//!
//! - [`scanner`]: máquina de estados que delimita las OSC.
//! - [`program_status`]: protocolo OSC 7501 de estado de programas.
//! - [`notify`]: notificaciones (OSC 9/777/1337) y directorio actual (OSC 7).

mod notify;
mod program_status;
mod scanner;

pub use notify::file_uri_to_path;
pub use program_status::{ProgramState, ProgramStatus};
pub(crate) use scanner::OscScanner;

/// Bytes máximos de cuerpo que se acumulan por OSC.
const OSC_LIMIT: usize = 8 * 1024;

/// Caracteres que no se aceptan en texto mostrado: controles y overrides
/// bidireccionales que podrían falsear lo que ve el usuario.
fn is_forbidden_text_character(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{202a}'
                | '\u{202b}'
                | '\u{202c}'
                | '\u{202d}'
                | '\u{202e}'
                | '\u{2066}'
                | '\u{2067}'
                | '\u{2068}'
                | '\u{2069}'
        )
}
