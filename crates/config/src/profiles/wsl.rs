//! Distros de WSL: listado (`wsl.exe -l -q`), decodificación y perfiles.

use super::tokenize::quote_token;
use super::{Profile, slugify};
use std::path::Path;

/// Tiempo máximo de espera a `wsl.exe -l -q`.
#[cfg(windows)]
const WSL_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(2_500);

/// Prefijos de distros internas que no son shells de usuario.
const HIDDEN_DISTRO_PREFIXES: &[&str] = &["docker-desktop", "rancher-desktop"];

/// Icono por prefijo del nombre de la distro (en minúsculas).
const DISTRO_ICONS: &[(&str, &str)] = &[
    ("ubuntu", "brand/ubuntu"),
    ("debian", "brand/debian"),
    ("kali", "brand/kalilinux"),
    ("opensuse", "brand/opensuse"),
    ("suse", "brand/opensuse"),
    ("fedora", "brand/fedora"),
    ("arch", "brand/archlinux"),
    ("alpine", "brand/alpinelinux"),
    ("almalinux", "brand/almalinux"),
    ("oraclelinux", "brand/oracle"),
];

/// Icono genérico de Linux.
const LINUX_ICON: &str = "brand/linux";

/// Distros WSL instaladas, en el orden de `wsl.exe -l -q`.
///
/// Bloquea como mucho ~2,5 s sin abrir ventana. Debe llamarse fuera del hilo
/// de UI.
#[cfg(windows)]
pub fn wsl_distros() -> Result<Vec<String>, String> {
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new("wsl.exe")
        .args(["-l", "-q"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("no se pudo ejecutar wsl.exe: {error}"))?;
    let deadline = Instant::now() + WSL_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("wsl.exe -l -q no respondió a tiempo".into());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("wsl.exe -l -q falló: {error}"));
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("no se pudo leer wsl.exe -l -q: {error}"))?;
    if !output.status.success() {
        // Sin distros, WSL imprime un mensaje y sale con error: no son nombres.
        let detail = decode_wsl_output(&output.stderr);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            "wsl.exe -l -q falló".into()
        } else {
            detail.to_owned()
        });
    }
    Ok(parse_wsl_distros(&decode_wsl_output(&output.stdout)))
}

/// Fuera de Windows no hay WSL.
#[cfg(not(windows))]
pub fn wsl_distros() -> Result<Vec<String>, String> {
    Err("WSL solo está disponible en Windows".into())
}

/// Parsea la salida ya decodificada de `wsl.exe -l -q`: quita ruido y
/// duplicados.
pub fn parse_wsl_distros(text: &str) -> Vec<String> {
    let mut distros: Vec<String> = Vec::new();
    for line in text.lines() {
        let name = line.trim().trim_matches('\0').trim();
        if name.is_empty() || name.eq_ignore_ascii_case("Windows Subsystem for Linux") {
            continue;
        }
        if !distros.iter().any(|known| known == name) {
            distros.push(name.to_owned());
        }
    }
    distros
}

/// Decodifica la salida de `wsl.exe`: UTF-16LE (con o sin BOM) o UTF-8.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "solo Windows lanza wsl.exe")
)]
pub(crate) fn decode_wsl_output(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    let odd_zeroes = bytes
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|byte| **byte == 0)
        .count();
    let half = bytes.len().div_ceil(2).max(1);
    if bytes.len() >= 2 && odd_zeroes * 2 >= half {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// `true` si la distro es interna (Docker/Rancher Desktop) y no se ofrece.
pub(crate) fn is_hidden_distro(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    HIDDEN_DISTRO_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

/// Perfil `wsl.exe -d <distro>` con id `wsl-<slug>` e icono por familia.
pub(crate) fn wsl_profile(distro: &str) -> Profile {
    let lower = distro.to_ascii_lowercase();
    let icon = DISTRO_ICONS
        .iter()
        .find(|(prefix, _)| lower.starts_with(prefix))
        .map_or(LINUX_ICON, |(_, icon)| icon);
    Profile::new(
        format!("wsl-{}", slugify(distro)),
        format!("{distro} (WSL)"),
        format!("wsl.exe -d {}", quote_token(distro)),
    )
    .with_icon(icon)
}

/// Extrae la distro de una línea tokenizada de `wsl.exe`.
///
/// `program` puede ser `wsl`, `wsl.exe` o una ruta. `-d`/`--distribution`
/// aceptan el valor como token siguiente o con `=`. Lo que venga tras `--` es
/// la línea de Linux y no se interpreta.
pub fn wsl_distro_from(program: &str, args: &[String]) -> Option<String> {
    let stem = Path::new(program).file_stem()?.to_str()?;
    if !stem.eq_ignore_ascii_case("wsl") {
        return None;
    }
    let mut arguments = args.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            break;
        }
        if argument == "-d" || argument == "--distribution" {
            return arguments.next().filter(|value| !value.is_empty()).cloned();
        }
        if let Some(value) = argument.strip_prefix("--distribution=") {
            return (!value.is_empty()).then(|| value.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;

    #[test]
    fn distro_list_filters_noise_and_duplicates() {
        let parsed = parse_wsl_distros(
            "Ubuntu\0\r\nWindows Subsystem for Linux\0\r\nDebian\0\r\nUbuntu\0\r\n",
        );
        assert_eq!(parsed, vec!["Ubuntu", "Debian"]);
    }

    #[test]
    fn output_decodes_utf16_and_utf8() {
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(
            "Ubuntu-22.04\r\nDebian\r\n"
                .encode_utf16()
                .flat_map(|unit| unit.to_le_bytes()),
        );
        assert_eq!(
            parse_wsl_distros(&decode_wsl_output(&utf16)),
            vec!["Ubuntu-22.04", "Debian"]
        );
        assert!(decode_wsl_output(b"Ubuntu\nDebian\n").contains("Debian"));
    }

    #[test]
    fn profiles_get_slug_ids_and_family_icons() {
        let ubuntu = wsl_profile("Ubuntu-22.04");
        assert_eq!(ubuntu.id.as_str(), "wsl-ubuntu-22-04");
        assert_eq!(ubuntu.command, "wsl.exe -d Ubuntu-22.04");
        assert_eq!(ubuntu.icon.as_deref(), Some("brand/ubuntu"));
        assert_eq!(ubuntu.wsl_distro().as_deref(), Some("Ubuntu-22.04"));
        let spaced = wsl_profile("My Distro");
        assert_eq!(spaced.command, "wsl.exe -d \"My Distro\"");
        assert_eq!(spaced.wsl_distro().as_deref(), Some("My Distro"));
        assert_eq!(spaced.icon.as_deref(), Some("brand/linux"));
        assert!(is_hidden_distro("docker-desktop-data"));
        assert!(!is_hidden_distro("Debian"));
    }

    #[test]
    fn distro_is_read_only_before_the_separator() {
        let profile = Profile::new(
            "wsl",
            "WSL",
            r"C:\Windows\System32\wsl.exe --distribution=Debian",
        );
        assert_eq!(profile.wsl_distro().as_deref(), Some("Debian"));
        let profile = Profile::new("wsl", "WSL", "wsl -- bash -d no");
        assert_eq!(profile.wsl_distro(), None);
        assert_eq!(Profile::new("wsl", "WSL", "wsl").wsl_distro(), None);
    }
}
