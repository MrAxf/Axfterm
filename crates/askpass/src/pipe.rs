//! Canal local: named pipe de Windows con acceso solo para el dueño.
//!
//! - El nombre lleva el pid y un sufijo aleatorio; la primera instancia se
//!   crea con `FILE_FLAG_FIRST_PIPE_INSTANCE`, así que nadie puede haberlo
//!   ocupado antes.
//! - `PIPE_REJECT_REMOTE_CLIENTS`: nunca se acepta un cliente de red.
//! - DACL `D:P(A;;GA;;;OW)(A;;GA;;;SY)`: el dueño (el usuario que arranca
//!   Axfterm) y SYSTEM; sin la lectura para «Todos» del descriptor por
//!   defecto.
//!
//! Fuera de Windows aún no hay canal: el servidor no arranca y los prompts se
//! quedan en la terminal.

/// Nombre del canal para un sufijo aleatorio.
pub(crate) fn endpoint_name(suffix: &str) -> String {
    format!(r"\\.\pipe\axfterm-askpass-{}-{suffix}", std::process::id())
}

#[cfg(windows)]
pub(crate) use windows::{Connection, Listener, connect};

#[cfg(not(windows))]
pub(crate) use unsupported::{Connection, Listener, connect};

#[cfg(windows)]
mod windows {
    use std::fs::File;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
    };

    use crate::AskpassError;

    /// Dueño y SYSTEM, sin herencia.
    const SDDL: &str = "D:P(A;;GA;;;OW)(A;;GA;;;SY)";
    /// Búfer de cada sentido del pipe.
    const BUFFER_BYTES: u32 = 16 * 1024;
    /// Intentos del cliente si todas las instancias están ocupadas.
    const CONNECT_ATTEMPTS: u32 = 10;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Descriptor de seguridad de [`SDDL`], liberado al soltarlo.
    struct Descriptor(PSECURITY_DESCRIPTOR);

    impl Descriptor {
        fn new() -> Result<Self, AskpassError> {
            let sddl = wide(SDDL);
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: `sddl` es UTF-16 terminado en NUL y vive durante la
            // llamada; `descriptor` recibe memoria de `LocalAlloc` que se
            // libera en `Drop`. El tamaño de salida admite nulo.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || descriptor.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(Self(descriptor))
        }
    }

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: el puntero salió de
            // `ConvertStringSecurityDescriptorToSecurityDescriptorW`, que lo
            // reserva con `LocalAlloc`, y se libera una sola vez.
            unsafe {
                LocalFree(self.0);
            }
        }
    }

    /// Crea una instancia del pipe a la espera de un cliente.
    fn create_instance(name: &[u16], first: bool) -> Result<OwnedHandle, AskpassError> {
        let descriptor = Descriptor::new()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        let open_mode = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // SAFETY: `name` es UTF-16 terminado en NUL; `attributes` y el
        // descriptor que apunta viven durante la llamada. El handle devuelto
        // se comprueba antes de envolverlo.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER_BYTES,
                BUFFER_BYTES,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: `handle` es un handle válido recién creado y pasa a ser
        // propiedad exclusiva del `OwnedHandle`.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// Servidor: siempre deja una instancia libre esperando.
    pub(crate) struct Listener {
        name: Vec<u16>,
        next: OwnedHandle,
    }

    impl std::fmt::Debug for Listener {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.debug_struct("Listener").finish_non_exhaustive()
        }
    }

    impl Listener {
        /// Crea la primera instancia; falla si el nombre ya existe.
        pub(crate) fn bind(endpoint: &str) -> Result<Self, AskpassError> {
            let name = wide(endpoint);
            let next = create_instance(&name, true)?;
            Ok(Self { name, next })
        }

        /// Espera al siguiente cliente (bloqueante).
        pub(crate) fn accept(&mut self) -> Result<Connection, AskpassError> {
            // SAFETY: `self.next` es un handle de pipe válido; sin
            // `OVERLAPPED` la llamada es síncrona.
            let ok = unsafe { ConnectNamedPipe(self.next.as_raw_handle(), std::ptr::null_mut()) };
            // SAFETY: lectura del último error del hilo, sin precondiciones.
            if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                let error = std::io::Error::last_os_error();
                // La instancia queda inservible: se reemplaza.
                self.next = create_instance(&self.name, false)?;
                return Err(error.into());
            }
            let connected = std::mem::replace(&mut self.next, create_instance(&self.name, false)?);
            Ok(Connection(File::from(connected)))
        }
    }

    /// Conexión con un cliente.
    #[derive(Debug)]
    pub(crate) struct Connection(pub(crate) File);

    impl Connection {
        /// `true` si el cliente cerró su extremo.
        pub(crate) fn is_closed(&self) -> bool {
            let mut available = 0u32;
            // SAFETY: handle válido mientras viva `self`; sin búfer de
            // lectura, solo se piden los bytes disponibles.
            let ok = unsafe {
                PeekNamedPipe(
                    self.0.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            };
            ok == 0
        }
    }

    /// Abre el canal como cliente, esperando si está ocupado.
    pub(crate) fn connect(endpoint: &str) -> Result<File, AskpassError> {
        let name = wide(endpoint);
        let mut attempt = 0;
        loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(endpoint)
            {
                Ok(file) => return Ok(file),
                Err(error)
                    if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && attempt < CONNECT_ATTEMPTS =>
                {
                    attempt += 1;
                    // SAFETY: `name` es UTF-16 terminado en NUL.
                    let waited = unsafe { WaitNamedPipeW(name.as_ptr(), 2_000) };
                    if waited == 0 {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

#[cfg(not(windows))]
mod unsupported {
    use crate::AskpassError;

    /// Sin canal fuera de Windows.
    #[derive(Debug)]
    pub(crate) struct Listener;

    impl Listener {
        pub(crate) fn bind(_: &str) -> Result<Self, AskpassError> {
            Err(AskpassError::Unsupported)
        }

        pub(crate) fn accept(&mut self) -> Result<Connection, AskpassError> {
            Err(AskpassError::Unsupported)
        }
    }

    /// Sin canal fuera de Windows.
    #[derive(Debug)]
    pub(crate) struct Connection(pub(crate) std::fs::File);

    impl Connection {
        pub(crate) fn is_closed(&self) -> bool {
            true
        }
    }

    pub(crate) fn connect(_: &str) -> Result<std::fs::File, AskpassError> {
        Err(AskpassError::Unsupported)
    }
}
