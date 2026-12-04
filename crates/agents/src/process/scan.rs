//! Escáner de procesos con `sysinfo`.

use std::time::{Duration, UNIX_EPOCH};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::{ProcessInfo, ProcessSnapshot};

/// Escáner de procesos para ejecutar en segundo plano.
///
/// No toca la UI y es `Send`: la app lo guarda tras un `Mutex`, llama a
/// [`scan`](Self::scan) en el executor de fondo y publica el snapshot en el
/// hilo de UI. Reutilizar la instancia evita repoblar `sysinfo` en cada tick.
pub struct ProcessScanner {
    system: Option<System>,
}

impl std::fmt::Debug for ProcessScanner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProcessScanner")
            .finish_non_exhaustive()
    }
}

impl Default for ProcessScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessScanner {
    /// Escáner vacío; el primer `scan` puebla el sistema.
    pub fn new() -> Self {
        Self {
            system: System::new().ok(),
        }
    }

    /// Refresca y devuelve todos los procesos visibles. Bloquea: llamar fuera
    /// del hilo de UI.
    pub fn scan(&mut self) -> ProcessSnapshot {
        let Some(system) = self.system.as_mut() else {
            return ProcessSnapshot::default();
        };
        // Línea de comandos y directorio se leen una vez por proceso: bastan
        // para clasificarlo y para asociarlo con su fichero de sesión.
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_cwd(UpdateKind::OnlyIfNotSet),
        );
        let mut processes: Vec<ProcessInfo> = system
            .processes()
            .values()
            .map(|process| ProcessInfo {
                pid: process.pid().as_u32(),
                parent: process.parent().map(|parent| parent.as_u32()),
                name: process.name().to_string_lossy().into_owned(),
                argv: process
                    .cmd()
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect(),
                cwd: process
                    .cwd()
                    .map(|cwd| cwd.to_string_lossy().into_owned())
                    .filter(|cwd| !cwd.is_empty()),
                start_time: Some(process.start_time())
                    .filter(|seconds| *seconds > 0)
                    .map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds)),
            })
            .collect();
        processes.sort_by_key(|process| process.pid);
        ProcessSnapshot::new(processes)
    }
}

#[cfg(test)]
mod tests {
    use super::ProcessScanner;

    fn assert_send<T: Send>() {}

    #[test]
    fn scanner_can_move_to_a_background_thread() {
        assert_send::<ProcessScanner>();
    }
}
