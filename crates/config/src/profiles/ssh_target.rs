//! Destino de un perfil SSH guardado (`[profiles.ssh]`).
//!
//! ```toml
//! [[profiles]]
//! id = "prod"
//! name = "Producción"
//! [profiles.ssh]
//! host = "prod.example.com"
//! user = "deploy"
//! port = 2222
//! identity = "~/.ssh/id_prod"
//! ```
//!
//! La tabla es la única fuente de verdad: el `command` del perfil se deriva
//! al cargar ([`SshTarget::command`]) con el `ssh` de `[ssh] binary`. Solo se
//! guarda la ruta de la clave; contraseñas y passphrases se piden al
//! conectar y no se guardan nunca.

use serde::{Deserialize, Serialize};

use super::tokenize::quote_token;

/// Tope de caracteres de `host` y `user`.
pub const MAX_SSH_TARGET_CHARS: usize = 255;
/// Tope de caracteres de `identity`.
pub const MAX_SSH_IDENTITY_CHARS: usize = 1024;
/// Puerto de SSH cuando no se indica.
pub const DEFAULT_SSH_PORT: u16 = 22;

/// `[profiles.ssh]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshTarget {
    /// Alias de `~/.ssh/config`, nombre o IP.
    pub host: String,
    /// Usuario remoto. Sin él, `ssh` usa el de `~/.ssh/config` o el local.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Puerto. Sin él, el de `~/.ssh/config` o 22.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Ruta de la clave privada (`-i`). `~` lo expande `ssh`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
}

impl SshTarget {
    /// Destino sin opciones.
    pub fn new(host: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            ..Self::default()
        }
    }

    /// Línea de comando: `<binary> -t [-p N] [-i clave] [user@]host`.
    pub fn command(&self, binary: &str) -> String {
        let binary = match binary.trim() {
            "" => "ssh",
            binary => binary,
        };
        let mut parts = vec![quote_token(binary), "-t".to_owned()];
        if let Some(port) = self.port {
            parts.push("-p".to_owned());
            parts.push(port.to_string());
        }
        if let Some(identity) = self.identity.as_deref() {
            parts.push("-i".to_owned());
            parts.push(quote_token(identity));
        }
        parts.push(quote_token(&self.destination()));
        parts.join(" ")
    }

    /// `user@host` o `host`.
    pub fn destination(&self) -> String {
        match self.user.as_deref() {
            Some(user) => format!("{user}@{}", self.host),
            None => self.host.clone(),
        }
    }

    /// Texto corto para mostrar: `user@host:puerto` (el puerto, si no es 22).
    pub fn label(&self) -> String {
        match self.port {
            Some(port) if port != DEFAULT_SSH_PORT => format!("{}:{port}", self.destination()),
            _ => self.destination(),
        }
    }

    /// Comprueba todos los campos. El error dice qué campo falla.
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        check_host(&self.host).map_err(|message| ("host", message))?;
        if let Some(user) = self.user.as_deref() {
            check_user(user).map_err(|message| ("user", message))?;
        }
        if let Some(port) = self.port {
            check_port(port).map_err(|message| ("port", message))?;
        }
        if let Some(identity) = self.identity.as_deref() {
            check_identity(identity).map_err(|message| ("identity", message))?;
        }
        Ok(())
    }
}

/// Host: no vacío, sin espacios ni control, sin `-` inicial (no inyecta
/// opciones en `ssh`) y sin `@` (el usuario va aparte).
pub fn check_host(host: &str) -> Result<(), String> {
    check_word(host, "el host")?;
    if host.contains('@') {
        return Err("el usuario va en su propio campo, sin «@»".into());
    }
    Ok(())
}

/// Usuario: mismas reglas que el host.
pub fn check_user(user: &str) -> Result<(), String> {
    check_word(user, "el usuario")?;
    if user.contains(['@', ':']) {
        return Err("el usuario no puede llevar «@» ni «:»".into());
    }
    Ok(())
}

/// Puerto distinto de 0.
pub fn check_port(port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("el puerto va de 1 a 65535".into());
    }
    Ok(())
}

/// Ruta de clave: no vacía, una línea, acotada.
pub fn check_identity(identity: &str) -> Result<(), String> {
    if identity.trim().is_empty() {
        return Err("la ruta de la clave está vacía".into());
    }
    if identity.chars().any(char::is_control) {
        return Err("la ruta de la clave no admite caracteres de control".into());
    }
    if identity.chars().count() > MAX_SSH_IDENTITY_CHARS {
        return Err(format!(
            "la ruta de la clave admite como mucho {MAX_SSH_IDENTITY_CHARS} caracteres"
        ));
    }
    Ok(())
}

fn check_word(value: &str, what: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(format!("{what} está vacío"));
    }
    if value
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(format!("{what} no admite espacios"));
    }
    if value.starts_with('-') {
        return Err(format!("{what} no puede empezar por «-»"));
    }
    if value.chars().count() > MAX_SSH_TARGET_CHARS {
        return Err(format!(
            "{what} admite como mucho {MAX_SSH_TARGET_CHARS} caracteres"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{ssh_host_from, tokenize};

    #[test]
    fn command_includes_only_the_given_options() {
        assert_eq!(SshTarget::new("prod").command("ssh"), "ssh -t prod");
        let full = SshTarget {
            host: "10.0.0.5".into(),
            user: Some("deploy".into()),
            port: Some(2222),
            identity: Some(r"C:\Users\Me Too\.ssh\id_ed25519".into()),
        };
        let command = full.command(r"C:\Program Files\OpenSSH\ssh.exe");
        let line = tokenize(&command).expect("comando válido");
        assert_eq!(line.program, r"C:\Program Files\OpenSSH\ssh.exe");
        assert_eq!(
            line.args,
            vec![
                "-t",
                "-p",
                "2222",
                "-i",
                r"C:\Users\Me Too\.ssh\id_ed25519",
                "deploy@10.0.0.5"
            ]
        );
        assert_eq!(
            ssh_host_from(&line.program, &line.args).as_deref(),
            Some("deploy@10.0.0.5")
        );
        assert_eq!(SshTarget::new("box").command("  "), "ssh -t box");
    }

    #[test]
    fn label_hides_the_default_port() {
        let mut target = SshTarget::new("box");
        assert_eq!(target.label(), "box");
        target.user = Some("me".into());
        target.port = Some(22);
        assert_eq!(target.label(), "me@box");
        target.port = Some(2200);
        assert_eq!(target.label(), "me@box:2200");
    }

    #[test]
    fn validation_names_the_failing_field() {
        assert!(SshTarget::new("prod").validate().is_ok());
        assert_eq!(SshTarget::new("").validate().map_err(|e| e.0), Err("host"));
        assert_eq!(
            SshTarget::new("-oProxyCommand=x")
                .validate()
                .map_err(|e| e.0),
            Err("host")
        );
        assert_eq!(
            SshTarget::new("a b").validate().map_err(|e| e.0),
            Err("host")
        );
        assert_eq!(
            SshTarget::new("me@box").validate().map_err(|e| e.0),
            Err("host")
        );
        let target = SshTarget {
            user: Some("a@b".into()),
            ..SshTarget::new("box")
        };
        assert_eq!(target.validate().map_err(|e| e.0), Err("user"));
        let target = SshTarget {
            port: Some(0),
            ..SshTarget::new("box")
        };
        assert_eq!(target.validate().map_err(|e| e.0), Err("port"));
        let target = SshTarget {
            identity: Some(" ".into()),
            ..SshTarget::new("box")
        };
        assert_eq!(target.validate().map_err(|e| e.0), Err("identity"));
    }
}
