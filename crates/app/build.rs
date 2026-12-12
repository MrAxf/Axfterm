//! Metadatos e icono de Windows embebidos en el ejecutable.
//!
//! `winresource` usa el `rc.exe` del Windows SDK. Solo se ejecuta al compilar
//! para Windows; el resto de plataformas no arrastra la dependencia.

fn main() {
    println!("cargo:rerun-if-changed=assets/axfterm.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/conpty");

    #[cfg(windows)]
    copy_conpty();

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/axfterm.ico");
        resource.set("ProductName", "Axfterm");
        resource.set("FileDescription", "Axfterm — terminal workspace");
        resource.set("OriginalFilename", "axfterm.exe");
        resource.set("InternalName", "axfterm");
        resource.set("LegalCopyright", "© 2026 Juan Andrés");
        resource.set("CompanyName", "Axfterm");
        resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
        resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        if let Err(error) = resource.compile() {
            // Un fallo del compilador de recursos no debe romper una build de
            // desarrollo sin SDK; se avisa y el binario sigue sin metadatos.
            // En release es distinto: publicar un binario sin icono ni versión
            // es un error visible y silencioso; el empaquetado aborta aquí.
            if std::env::var("PROFILE").as_deref() == Ok("release") {
                panic!(
                    "no se pudieron embeber el icono y los metadatos de Windows: {error}. \
                     Instala el Windows SDK (rc.exe) o define RC antes de empaquetar."
                );
            }
            println!("cargo:warning=no se pudieron embeber los metadatos de Windows: {error}");
        }
    }
}

/// Copia la ConPTY vendorizada junto a `axfterm.exe`.
///
/// La ConPTY del sistema filtra Sixel y kitty graphics; `portable-pty` usa el
/// `conpty.dll` de la carpeta del ejecutable si existe (ver
/// `assets/conpty/README.md`). `OUT_DIR` es `target/<perfil>/build/<crate>/out`,
/// así que la carpeta del exe está tres niveles por encima.
#[cfg(windows)]
fn copy_conpty() {
    let Some(out_dir) = std::env::var_os("OUT_DIR") else {
        return;
    };
    let out_dir = std::path::PathBuf::from(out_dir);
    let Some(profile_dir) = out_dir.ancestors().nth(3) else {
        return;
    };
    let source = std::path::Path::new("assets/conpty/x64");
    for name in ["conpty.dll", "OpenConsole.exe"] {
        let from = source.join(name);
        let to = profile_dir.join(name);
        if let Err(error) = std::fs::copy(&from, &to) {
            // Un exe en uso (Axfterm abierto) bloquea el fichero; la copia
            // anterior sigue valiendo, así que basta con avisar.
            println!(
                "cargo:warning=no se pudo copiar {} a {}: {error}",
                from.display(),
                to.display()
            );
        }
    }
}
