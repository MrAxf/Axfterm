//! Socket en escucha y su agrupación por `(pid, puerto)`.

use std::collections::BTreeMap;
use std::net::IpAddr;

/// Un socket TCP en escucha tal como lo informa el sistema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Listener {
    /// Dirección local (`0.0.0.0`/`::` = todas las interfaces).
    pub address: IpAddr,
    /// Puerto local.
    pub port: u16,
    /// Proceso que posee el socket.
    pub pid: u32,
}

/// Un puerto de un proceso, con todas las direcciones en que escucha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortEntry {
    /// Puerto local.
    pub port: u16,
    /// Proceso dueño.
    pub pid: u32,
    /// Direcciones, ordenadas y sin repetir.
    pub addresses: Vec<IpAddr>,
}

impl PortEntry {
    /// Clave estable de la fila: `pid:puerto`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.pid, self.port)
    }

    /// Dirección preferida para abrir: la que escucha en todas las
    /// interfaces o en loopback; si no, la primera.
    fn preferred(&self) -> Option<IpAddr> {
        self.addresses
            .iter()
            .copied()
            .find(|address| address.is_unspecified() || address.is_loopback())
            .or_else(|| self.addresses.first().copied())
    }

    /// `scheme://host:puerto`: todas las interfaces o loopback dan
    /// `localhost`; una IP concreta se usa tal cual (IPv6 entre corchetes).
    pub fn url(&self, scheme: &str) -> String {
        let host = match self.preferred() {
            None => "localhost".to_owned(),
            Some(address) if address.is_unspecified() || address.is_loopback() => {
                "localhost".to_owned()
            }
            Some(IpAddr::V6(address)) => format!("[{address}]"),
            Some(IpAddr::V4(address)) => address.to_string(),
        };
        format!("{scheme}://{host}:{}", self.port)
    }

    /// Solo accesible desde esta máquina.
    pub fn is_loopback_only(&self) -> bool {
        !self.addresses.is_empty() && self.addresses.iter().all(IpAddr::is_loopback)
    }

    /// Direcciones para mostrar: `*` si escucha en todas las interfaces.
    pub fn address_label(&self) -> String {
        if self.addresses.iter().any(IpAddr::is_unspecified) {
            return "*".to_owned();
        }
        self.addresses
            .iter()
            .map(IpAddr::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Une los sockets del mismo `(pid, puerto)` y ordena por puerto.
pub fn group(listeners: impl IntoIterator<Item = Listener>) -> Vec<PortEntry> {
    let mut by_key: BTreeMap<(u16, u32), Vec<IpAddr>> = BTreeMap::new();
    for listener in listeners {
        by_key
            .entry((listener.port, listener.pid))
            .or_default()
            .push(listener.address);
    }
    by_key
        .into_iter()
        .map(|((port, pid), mut addresses)| {
            addresses.sort();
            addresses.dedup();
            PortEntry {
                port,
                pid,
                addresses,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn listener(address: impl Into<IpAddr>, port: u16, pid: u32) -> Listener {
        Listener {
            address: address.into(),
            port,
            pid,
        }
    }

    #[test]
    fn groups_ipv4_and_ipv6_of_the_same_process() {
        let entries = group([
            listener(Ipv6Addr::UNSPECIFIED, 3000, 7),
            listener(Ipv4Addr::UNSPECIFIED, 3000, 7),
            listener(Ipv4Addr::LOCALHOST, 80, 9),
            listener(Ipv4Addr::UNSPECIFIED, 3000, 7),
        ]);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].port, 80);
        assert_eq!(entries[1].addresses.len(), 2);
        assert_eq!(entries[1].key(), "7:3000");
        assert_eq!(entries[1].address_label(), "*");
    }

    #[test]
    fn urls_prefer_localhost() {
        let any = group([listener(Ipv4Addr::UNSPECIFIED, 5173, 1)]);
        assert_eq!(any[0].url("http"), "http://localhost:5173");
        let loopback6 = group([listener(Ipv6Addr::LOCALHOST, 8000, 1)]);
        assert_eq!(loopback6[0].url("https"), "https://localhost:8000");
        assert!(loopback6[0].is_loopback_only());
        let lan = group([listener(Ipv4Addr::new(192, 168, 1, 5), 8080, 1)]);
        assert_eq!(lan[0].url("http"), "http://192.168.1.5:8080");
        assert!(!lan[0].is_loopback_only());
        let link_local = Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1);
        let v6 = group([listener(link_local, 9, 1)]);
        assert_eq!(v6[0].url("http"), "http://[fe80::1]:9");
    }
}
