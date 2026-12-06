//! Windows: `GetExtendedTcpTable(TCP_TABLE_OWNER_PID_LISTENER)` para IPv4 e
//! IPv6.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use super::port_from_raw;
use crate::{Listener, PortsError};

/// Reintentos si la tabla crece entre la consulta del tamaño y la lectura.
const MAX_ATTEMPTS: usize = 4;

/// Sockets TCP en escucha de IPv4 e IPv6 con su pid.
pub fn list() -> Result<Vec<Listener>, PortsError> {
    let mut listeners = Vec::new();
    let v4 = table(AF_INET)?;
    listeners.extend(rows::<MIB_TCPROW_OWNER_PID>(&v4).map(|row| Listener {
        address: IpAddr::V4(Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes())),
        port: port_from_raw(row.dwLocalPort),
        pid: row.dwOwningPid,
    }));
    let v6 = table(AF_INET6)?;
    listeners.extend(rows::<MIB_TCP6ROW_OWNER_PID>(&v6).map(|row| Listener {
        address: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
        port: port_from_raw(row.dwLocalPort),
        pid: row.dwOwningPid,
    }));
    Ok(listeners)
}

/// Búfer con la tabla de la familia `family`, alineado a `u32` (la
/// cabecera y las filas solo tienen campos de 4 bytes o arrays de bytes).
fn table(family: u16) -> Result<Vec<u32>, PortsError> {
    let mut size: u32 = 0;
    let mut buffer: Vec<u32> = Vec::new();
    for _ in 0..MAX_ATTEMPTS {
        // SAFETY: `buffer` tiene al menos `size` bytes (o es vacío con
        // `size == 0`, en cuyo caso la API solo escribe el tamaño necesario
        // en `size`); ambos punteros son válidos durante la llamada.
        let code = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr().cast(),
                &mut size,
                0,
                u32::from(family),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match code {
            NO_ERROR => return Ok(buffer),
            ERROR_INSUFFICIENT_BUFFER => {
                // Holgura por si aparecen sockets antes del siguiente intento.
                let words = (size as usize).div_ceil(4) + 64;
                buffer = vec![0; words];
                size = u32::try_from(words * 4).unwrap_or(u32::MAX);
            }
            other => return Err(PortsError::Os(other)),
        }
    }
    Err(PortsError::Os(ERROR_INSUFFICIENT_BUFFER))
}

/// Filas de una tabla `MIB_TCP*TABLE_OWNER_PID`: un `u32` con el número de
/// entradas seguido del array de filas.
fn rows<R: Copy>(buffer: &[u32]) -> impl Iterator<Item = R> + '_ {
    let bytes = std::mem::size_of_val(buffer);
    let count = buffer.first().copied().unwrap_or(0) as usize;
    let header = std::mem::size_of::<u32>();
    let row = std::mem::size_of::<R>();
    let fit = bytes.saturating_sub(header) / row.max(1);
    (0..count.min(fit)).map(move |index| {
        // SAFETY: `header + (index + 1) * row <= bytes` por `fit`, así que la
        // fila está entera dentro del búfer; `read_unaligned` no exige
        // alineación y `R` es un struct `repr(C)` de enteros y bytes sin
        // invariantes, válido para cualquier patrón de bits.
        unsafe {
            buffer
                .as_ptr()
                .cast::<u8>()
                .add(header + index * row)
                .cast::<R>()
                .read_unaligned()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_live_table() {
        // Abre un puerto propio y comprueba que aparece con nuestro pid.
        let Ok(socket) = std::net::TcpListener::bind("127.0.0.1:0") else {
            return;
        };
        let Ok(address) = socket.local_addr() else {
            return;
        };
        let listeners = list().unwrap_or_default();
        assert!(listeners.iter().any(|listener| {
            listener.port == address.port() && listener.pid == std::process::id()
        }));
    }

    #[test]
    fn rows_never_read_past_the_buffer() {
        // Cabecera que promete 100 filas en un búfer con sitio para una.
        let row_words = std::mem::size_of::<MIB_TCPROW_OWNER_PID>() / 4;
        let mut buffer = vec![0u32; 1 + row_words];
        buffer[0] = 100;
        buffer[row_words] = 42; // dwOwningPid de la primera fila.
        let rows: Vec<MIB_TCPROW_OWNER_PID> = rows(&buffer).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].dwOwningPid, 42);
    }
}
