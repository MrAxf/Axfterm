//! Lectura de los sockets TCP en escucha, por plataforma.

#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
pub use other::list;
#[cfg(windows)]
pub use windows::list;

/// Puerto desde el `DWORD` de la tabla del sistema: los dos primeros bytes
/// en memoria son el puerto en orden de red; el resto se ignora.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "solo lo usa el lector de Windows")
)]
fn port_from_raw(raw: u32) -> u16 {
    let bytes = raw.to_ne_bytes();
    u16::from_be_bytes([bytes[0], bytes[1]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_is_read_in_network_order() {
        let raw = u32::from_ne_bytes([0x0B, 0xB8, 0, 0]);
        assert_eq!(port_from_raw(raw), 3000);
        let raw = u32::from_ne_bytes([0x1F, 0x90, 0xAA, 0xBB]);
        assert_eq!(port_from_raw(raw), 8080);
    }
}
