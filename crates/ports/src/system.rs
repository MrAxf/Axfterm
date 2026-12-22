//! Conocimiento de procesos: los del sistema (se ocultan por defecto) y los
//! relés que reenvían puertos de otra máquina (no se cierran desde aquí).

/// Procesos del sistema cuyos puertos son ruido para un desarrollador.
const SYSTEM_PROCESSES: &[&str] = &[
    "system",
    "idle",
    "svchost",
    "lsass",
    "wininit",
    "services",
    "spoolsv",
    "smss",
    "csrss",
    "winlogon",
    "searchindexer",
    "msmpeng",
    "nissrv",
    "mdnsresponder",
];

/// Relés: `(proceso, etiqueta)`. Reenvían puertos de WSL o de contenedores;
/// cerrarlos rompería el reenvío, no el servidor.
const RELAY_PROCESSES: &[(&str, &str)] = &[
    ("wslrelay", "WSL"),
    ("wslhost", "WSL"),
    ("com.docker.backend", "Docker"),
    ("com.docker.proxy", "Docker"),
    ("vpnkit", "Docker"),
    ("docker-proxy", "Docker"),
    ("host-switch", "Rancher"),
    ("gvproxy", "Podman"),
    ("win-sshproxy", "Podman"),
];

/// Nombre base en minúsculas, sin ruta ni `.exe`.
fn stem(name: &str) -> String {
    let base = name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    match base.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => base,
    }
}

/// Pid reservado del sistema (Idle y System en Windows, init en Unix).
pub fn is_reserved_pid(pid: u32) -> bool {
    matches!(pid, 0 | 1 | 4)
}

/// Proceso del sistema (por pid reservado o por nombre).
pub fn is_system(pid: u32, name: &str) -> bool {
    is_reserved_pid(pid) || SYSTEM_PROCESSES.contains(&stem(name).as_str())
}

/// Etiqueta del relé (`WSL`, `Docker`…) si el proceso reenvía puertos.
pub fn relay(name: &str) -> Option<&'static str> {
    let stem = stem(name);
    RELAY_PROCESSES
        .iter()
        .find(|(process, _)| *process == stem)
        .map(|(_, label)| *label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_system_processes() {
        assert!(is_system(4, "System"));
        assert!(is_system(900, r"C:\Windows\System32\svchost.exe"));
        assert!(!is_system(900, "node.exe"));
    }

    #[test]
    fn recognises_relays() {
        assert_eq!(relay("wslrelay.exe"), Some("WSL"));
        assert_eq!(relay("com.docker.backend.exe"), Some("Docker"));
        assert_eq!(relay("python.exe"), None);
    }
}
