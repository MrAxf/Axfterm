//! Puertos en escucha dentro de una distro WSL.
//!
//! Un servidor de WSL escucha en la red de Linux: en Windows aparece como
//! `wslrelay.exe` (red NAT) o no aparece (red *mirrored*), y en ningún caso
//! con su proceso real. Aquí se leen los sockets dentro de la distro con
//! `ss -Htlnp` y, de cada proceso dueño, su ejecutable (`/proc/<pid>/exe`,
//! o `comm` si no se puede leer) y su directorio de trabajo
//! (`/proc/<pid>/cwd`), en una sola llamada a `wsl.exe` con un script
//! constante (sin datos del usuario).
//!
//! Todo bloquea: se llama desde el executor de fondo.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axf_files::wsl;

use crate::{Listener, PortsError};

/// Separador entre la salida de `ss` y la de los procesos.
const SEPARATOR: &str = "@@axf@@";

/// Script de [`list`]: sockets en escucha y, por cada pid, nombre y carpeta.
/// Si falta `ss` sale con 127 para dar un error accionable.
const SCRIPT: &str = r#"command -v ss >/dev/null 2>&1 || exit 127
out=$(ss -Htlnp 2>/dev/null)
printf '%s\n' "$out"
echo '@@axf@@'
for p in $(printf '%s\n' "$out" | grep -o 'pid=[0-9]*' | cut -d= -f2 | sort -u); do
  n=$(readlink /proc/$p/exe 2>/dev/null); n=${n##*/}; [ -n "$n" ] || n=$(cat /proc/$p/comm 2>/dev/null)
  printf '%s\t%s\t%s\n' "$p" "$n" "$(readlink /proc/$p/cwd 2>/dev/null)"
done"#;

/// Proceso de Linux dueño de un puerto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WslProcess {
    /// Nombre del ejecutable.
    pub name: String,
    /// Directorio de trabajo (POSIX), si se pudo leer.
    pub cwd: Option<String>,
}

/// Resultado de leer los puertos de una distro.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WslScan {
    /// Sockets en escucha con el pid de Linux.
    pub listeners: Vec<Listener>,
    /// `pid de Linux → proceso`.
    pub processes: HashMap<u32, WslProcess>,
}

/// Sockets TCP en escucha de la distro `distro`.
pub fn list(distro: &str) -> Result<WslScan, PortsError> {
    let output = wsl::run(
        wsl::command(distro, &["-e", "sh", "-c", SCRIPT]),
        wsl::TIMEOUT,
    )
    .map_err(|error| PortsError::Wsl(error.to_string()))?;
    if output.status.code() == Some(127) {
        return Err(PortsError::Wsl(format!(
            "falta `ss` en {distro}: instala iproute2"
        )));
    }
    if !output.status.success() {
        let detail = wsl::decode(&output.stderr);
        let detail = detail.trim();
        return Err(PortsError::Wsl(if detail.is_empty() {
            format!("no se pudieron leer los puertos de {distro}")
        } else {
            detail.lines().next().unwrap_or(detail).to_owned()
        }));
    }
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

/// Cierra `pid` (y sus hijos directos) dentro de la distro con `SIGTERM`.
pub fn kill(distro: &str, pid: u32) -> Result<(), PortsError> {
    if pid <= 1 {
        return Err(PortsError::Protected(pid));
    }
    let pid = pid.to_string();
    let output = wsl::run(
        wsl::command(
            distro,
            &[
                "-e",
                "sh",
                "-c",
                r#"pkill -TERM -P "$1" 2>/dev/null; kill -TERM "$1""#,
                "sh",
                &pid,
            ],
        ),
        wsl::TIMEOUT,
    )
    .map_err(|error| PortsError::KillFailed(error.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(PortsError::KillFailed(if detail.is_empty() {
        format!("código {}", output.status.code().unwrap_or(-1))
    } else {
        detail
    }))
}

/// Separa la salida del script en sockets y procesos.
fn parse(text: &str) -> WslScan {
    let (sockets, processes) = text.split_once(SEPARATOR).unwrap_or((text, ""));
    WslScan {
        listeners: sockets.lines().flat_map(parse_ss_line).collect(),
        processes: processes.lines().filter_map(parse_process).collect(),
    }
}

/// Una línea de `ss -Htlnp`:
/// `LISTEN 0 511 0.0.0.0:3000 0.0.0.0:* users:(("node",pid=12,fd=19))`.
/// Sin `users:` (proceso de otro usuario) no hay pid y se ignora.
fn parse_ss_line(line: &str) -> Vec<Listener> {
    let mut fields = line.split_whitespace();
    let Some(local) = fields.nth(3) else {
        return Vec::new();
    };
    let Some((address, port)) = split_address(local) else {
        return Vec::new();
    };
    pids(line)
        .into_iter()
        .map(|pid| Listener { address, port, pid })
        .collect()
}

/// `0.0.0.0:80`, `[::]:80`, `127.0.0.53%lo:53`, `*:80`.
fn split_address(local: &str) -> Option<(IpAddr, u16)> {
    let (host, port) = local.rsplit_once(':')?;
    let port = port.parse().ok()?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host.split_once('%').map_or(host, |(host, _)| host);
    let address = match host {
        "*" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        "::" => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        host => host.parse().ok()?,
    };
    Some((address, port))
}

/// Pids de `users:(("a",pid=1,fd=3),("b",pid=2,fd=4))`, sin repetir.
fn pids(line: &str) -> Vec<u32> {
    let mut pids: Vec<u32> = line
        .split("pid=")
        .skip(1)
        .filter_map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

/// `pid\tnombre\tcwd`.
fn parse_process(line: &str) -> Option<(u32, WslProcess)> {
    let mut parts = line.splitn(3, '\t');
    let pid = parts.next()?.trim().parse().ok()?;
    let name = parts.next().unwrap_or("").trim().to_owned();
    let cwd = parts
        .next()
        .map(str::trim)
        .filter(|cwd| !cwd.is_empty())
        .map(str::to_owned);
    Some((pid, WslProcess { name, cwd }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
LISTEN 0      5            0.0.0.0:8000       0.0.0.0:*    users:((\"python3\",pid=1234,fd=3))
LISTEN 0      4096   127.0.0.53%lo:53         0.0.0.0:*
LISTEN 0      511             [::]:5173          [::]:*    users:((\"node\",pid=99,fd=20))
LISTEN 0      511        127.0.0.1:9000       0.0.0.0:*    users:((\"nginx\",pid=7,fd=6),(\"nginx\",pid=8,fd=6))
LISTEN 0      128                *:80               *:*    users:((\"httpd\",pid=5,fd=4))
@@axf@@
1234\tpython3\t/home/ana/web app
99\tnode\t/home/ana/shop
7\tnginx\t
";

    #[test]
    fn parses_sockets_and_processes() {
        let scan = parse(SAMPLE);
        let found: Vec<(String, u16, u32)> = scan
            .listeners
            .iter()
            .map(|l| (l.address.to_string(), l.port, l.pid))
            .collect();
        assert_eq!(
            found,
            [
                ("0.0.0.0".to_owned(), 8000, 1234),
                ("::".to_owned(), 5173, 99),
                ("127.0.0.1".to_owned(), 9000, 7),
                ("127.0.0.1".to_owned(), 9000, 8),
                ("0.0.0.0".to_owned(), 80, 5),
            ]
        );
        assert_eq!(
            scan.processes.get(&1234),
            Some(&WslProcess {
                name: "python3".into(),
                cwd: Some("/home/ana/web app".into()),
            })
        );
        assert_eq!(scan.processes.get(&7).and_then(|p| p.cwd.clone()), None);
        assert_eq!(scan.processes.len(), 3);
    }

    #[test]
    fn addresses_with_interface_and_brackets() {
        assert_eq!(
            split_address("[fe80::1%eth0]:22"),
            Some((IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)), 22))
        );
        assert_eq!(split_address("basura"), None);
    }

    #[test]
    fn empty_output_is_empty() {
        assert_eq!(parse(""), WslScan::default());
    }
}
