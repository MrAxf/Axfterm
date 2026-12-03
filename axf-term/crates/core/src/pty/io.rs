//! E/S del PTY: escritor compartido, hilo lector y hilo de espera del proceso.

use crate::engine::ParserCommand;
use portable_pty::Child;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

/// Escritor compartido hacia el PTY (teclado de la vista y respuestas del
/// motor).
#[derive(Clone)]
pub struct PtyWriter {
    inner: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl std::fmt::Debug for PtyWriter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PtyWriter").finish_non_exhaustive()
    }
}

impl PtyWriter {
    /// Crea un escritor a partir de cualquier destino `Send`.
    pub(crate) fn new(writer: Box<dyn Write + Send>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(writer)),
        }
    }

    /// Escribe bytes al PTY y hace flush; no bloquea al hilo de UI salvo el
    /// coste del syscall.
    pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        let mut writer = match self.inner.lock() {
            Ok(writer) => writer,
            Err(poisoned) => poisoned.into_inner(),
        };
        writer.write_all(bytes)?;
        writer.flush()
    }
}

/// Estado de salida del proceso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitInfo {
    /// Código de salida, si el sistema lo expone.
    pub code: Option<u32>,
    /// `true` si el proceso terminó con éxito.
    pub success: bool,
}

impl ExitInfo {
    fn from_status(status: &portable_pty::ExitStatus) -> Self {
        Self {
            code: Some(status.exit_code()),
            success: status.success(),
        }
    }

    /// Texto corto para la UI.
    pub fn label(self) -> String {
        match (self.success, self.code) {
            (true, Some(code)) => format!("proceso terminado (código {code})"),
            (true, None) => "proceso terminado".into(),
            (false, Some(code)) => format!("proceso terminado con error (código {code})"),
            (false, None) => "proceso terminado con error".into(),
        }
    }
}

/// Hilo lector: reenvía la salida del PTY al parser hasta EOF.
pub(super) fn read_loop(
    mut reader: Box<dyn Read + Send>,
    output: async_channel::Sender<ParserCommand>,
) {
    let mut buffer = vec![0u8; 32 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => {
                let _ = output.send_blocking(ParserCommand::Eof);
                break;
            }
            Ok(read) => {
                let bytes = buffer[..read].to_vec();
                if output.send_blocking(ParserCommand::Bytes(bytes)).is_err() {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                let _ = output.send_blocking(ParserCommand::Eof);
                break;
            }
        }
    }
}

/// Hilo de espera: publica el código de salida del proceso.
pub(super) fn wait_loop(
    mut child: Box<dyn Child + Send + Sync>,
    exit: Arc<Mutex<Option<ExitInfo>>>,
    output: async_channel::Sender<ParserCommand>,
) {
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(_) => return,
        }
    };

    let info = ExitInfo::from_status(&status);
    if let Ok(mut slot) = exit.lock() {
        *slot = Some(info);
    }
    let _ = output.send_blocking(ParserCommand::Exited(info));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_label_is_explainable() {
        assert_eq!(
            ExitInfo {
                code: Some(0),
                success: true
            }
            .label(),
            "proceso terminado (código 0)"
        );
        assert_eq!(
            ExitInfo {
                code: Some(7),
                success: false
            }
            .label(),
            "proceso terminado con error (código 7)"
        );
    }

    #[test]
    fn reader_loop_stops_when_the_channel_is_closed() {
        let (sender, receiver) = async_channel::bounded(1);
        receiver.close();
        let input = std::io::Cursor::new(vec![b'a'; 64 * 1024]);
        read_loop(Box::new(input), sender);
        assert!(receiver.try_recv().is_err());
    }
}
