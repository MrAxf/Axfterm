//! Pasos del asistente y validación de cada campo, sin GPUI.
//!
//! La validación reutiliza la de `axf_config` ([`axf_config::SshTarget`]):
//! lo que el asistente acepta es exactamente lo que `config.toml` admite.

use axf_config::{Config, Profile, ProfileId, SshTarget};

/// Pasos, en orden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Escribir a mano o importar un `Host` de `~/.ssh/config`.
    Origin,
    Host,
    User,
    Port,
    Identity,
    Name,
    Summary,
}

impl Step {
    pub(super) const ALL: [Self; 7] = [
        Self::Origin,
        Self::Host,
        Self::User,
        Self::Port,
        Self::Identity,
        Self::Name,
        Self::Summary,
    ];

    /// Posición en [`Self::ALL`].
    pub(super) fn index(self) -> usize {
        Self::ALL.iter().position(|step| *step == self).unwrap_or(0)
    }

    pub(super) fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub(super) fn previous(self) -> Option<Self> {
        Self::ALL.get(self.index().checked_sub(1)?).copied()
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Origin => "Origen",
            Self::Host => "Host",
            Self::User => "Usuario (opcional)",
            Self::Port => "Puerto (opcional)",
            Self::Identity => "Clave privada (opcional)",
            Self::Name => "Nombre",
            Self::Summary => "Resumen",
        }
    }

    pub(super) fn hint(self) -> &'static str {
        match self {
            Self::Origin => "↑↓ elige · Enter sigue · un Host de ~/.ssh/config rellena el destino",
            Self::Host => "Nombre, IP o alias de ~/.ssh/config, sin usuario",
            Self::User => "Vacío: el de ~/.ssh/config o tu usuario local",
            Self::Port => "Vacío: el de ~/.ssh/config o 22",
            Self::Identity => "Solo se guarda la ruta; la passphrase se pide al conectar",
            Self::Name => "Cómo aparece en menús y proyectos",
            Self::Summary => "Ctrl+Enter o Enter guarda · Esc vuelve",
        }
    }
}

/// Lo escrito en los campos de texto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fields {
    pub(super) host: String,
    pub(super) user: String,
    pub(super) port: String,
    pub(super) identity: String,
    pub(super) name: String,
}

impl Fields {
    /// Campos de un perfil existente (modo edición).
    pub(super) fn from_profile(profile: &Profile) -> Self {
        let target = profile.ssh.clone().unwrap_or_default();
        Self {
            host: target.host,
            user: target.user.unwrap_or_default(),
            port: target.port.map(|port| port.to_string()).unwrap_or_default(),
            identity: target.identity.unwrap_or_default(),
            name: profile.name.clone(),
        }
    }
}

/// Texto recortado; `None` si queda vacío.
fn optional(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Puerto opcional: vacío o un número de 1 a 65535.
pub(super) fn parse_port(text: &str) -> Result<Option<u16>, String> {
    let Some(text) = optional(text) else {
        return Ok(None);
    };
    match text.parse::<u16>() {
        Ok(port) if port > 0 => Ok(Some(port)),
        _ => Err("El puerto es un número de 1 a 65535.".into()),
    }
}

/// Primera letra en mayúscula para los mensajes de `axf_config`.
fn sentence(message: String) -> String {
    let mut characters = message.chars();
    match characters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), characters.as_str()),
        None => message,
    }
}

/// Comprueba el campo de un paso. Los pasos sin campo siempre valen.
pub(super) fn check(step: Step, fields: &Fields) -> Result<(), String> {
    match step {
        Step::Host => axf_config::check_host(fields.host.trim()).map_err(sentence),
        Step::User => optional(&fields.user)
            .map_or(Ok(()), |user| axf_config::check_user(&user))
            .map_err(sentence),
        Step::Port => parse_port(&fields.port).map(|_| ()),
        Step::Identity => optional(&fields.identity)
            .map_or(Ok(()), |identity| axf_config::check_identity(&identity))
            .map_err(sentence),
        Step::Name => {
            let name = fields.name.trim();
            if name.is_empty() {
                Err("Ponle un nombre al perfil.".into())
            } else if name.chars().count() > axf_config::MAX_PROFILE_NAME_CHARS {
                Err(format!(
                    "El nombre admite como mucho {} caracteres.",
                    axf_config::MAX_PROFILE_NAME_CHARS
                ))
            } else {
                Ok(())
            }
        }
        Step::Origin | Step::Summary => Ok(()),
    }
}

/// Primer paso con un error, para llevar al usuario a él.
pub(super) fn first_invalid(fields: &Fields) -> Option<(Step, String)> {
    Step::ALL
        .into_iter()
        .find_map(|step| check(step, fields).err().map(|error| (step, error)))
}

/// Destino SSH de los campos (sin validar).
pub(super) fn target(fields: &Fields) -> SshTarget {
    SshTarget {
        host: fields.host.trim().to_owned(),
        user: optional(&fields.user),
        port: parse_port(&fields.port).ok().flatten(),
        identity: optional(&fields.identity),
    }
}

/// Perfil listo para guardar. En edición conserva id, icono y comandos de
/// agente; uno nuevo recibe un id libre en `config`.
pub(super) fn build_profile(
    fields: &Fields,
    config: &Config,
    editing: Option<&Profile>,
) -> Result<Profile, (Step, String)> {
    if let Some(invalid) = first_invalid(fields) {
        return Err(invalid);
    }
    let name = fields.name.trim();
    let binary = &config.ssh.binary;
    let profile = match editing {
        Some(existing) => {
            let mut profile = existing.clone();
            profile.name = name.to_owned();
            profile.ssh = Some(target(fields));
            profile.derive_command(binary);
            profile
        }
        None => {
            let id: ProfileId = config.unique_profile_id(name);
            Profile::ssh(id, name, target(fields), binary)
        }
    };
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(host: &str) -> Fields {
        Fields {
            host: host.into(),
            name: host.into(),
            ..Fields::default()
        }
    }

    #[test]
    fn steps_walk_in_order() {
        assert_eq!(Step::Origin.next(), Some(Step::Host));
        assert_eq!(Step::Summary.next(), None);
        assert_eq!(Step::Origin.previous(), None);
        assert_eq!(Step::Summary.previous(), Some(Step::Name));
    }

    #[test]
    fn optional_fields_may_be_empty() {
        let fields = fields("prod");
        for step in Step::ALL {
            assert!(check(step, &fields).is_ok(), "{step:?}");
        }
        assert_eq!(parse_port("  "), Ok(None));
        assert_eq!(parse_port("2222"), Ok(Some(2222)));
        assert!(parse_port("0").is_err());
        assert!(parse_port("70000").is_err());
        assert!(parse_port("22a").is_err());
    }

    #[test]
    fn invalid_fields_point_to_their_step() {
        let mut bad = fields("me@box");
        assert_eq!(first_invalid(&bad).map(|(step, _)| step), Some(Step::Host));
        bad.host = "box".into();
        bad.port = "x".into();
        assert_eq!(first_invalid(&bad).map(|(step, _)| step), Some(Step::Port));
        bad.port.clear();
        bad.name = " ".into();
        assert_eq!(first_invalid(&bad).map(|(step, _)| step), Some(Step::Name));
        let error = check(Step::Host, &fields("")).expect_err("vacío");
        assert!(error.starts_with('E') && error.ends_with('.'), "{error}");
    }

    #[test]
    fn new_profiles_get_a_free_id_and_a_derived_command() {
        let mut config = Config::default();
        config.upsert_profile(Profile::ssh("prod", "Prod", SshTarget::new("x"), "ssh"));
        let fields = Fields {
            host: "10.0.0.5".into(),
            user: " deploy ".into(),
            port: "2222".into(),
            identity: String::new(),
            name: "Prod".into(),
        };
        let profile = build_profile(&fields, &config, None).expect("perfil");
        assert_eq!(profile.id.as_str(), "prod-2");
        assert_eq!(profile.command, "ssh -t -p 2222 deploy@10.0.0.5");
        assert_eq!(profile.icon.as_deref(), Some(axf_config::SSH_ICON));
    }

    #[test]
    fn editing_keeps_the_id_and_round_trips_the_fields() {
        let config = Config::default();
        let mut original = Profile::ssh("prod", "Prod", SshTarget::new("box"), "ssh");
        original.icon = Some("brand/linux".into());
        let mut fields = Fields::from_profile(&original);
        assert_eq!(fields, self::fields("box").with_name("Prod"));
        fields.port = "2200".into();
        let edited = build_profile(&fields, &config, Some(&original)).expect("perfil");
        assert_eq!(edited.id.as_str(), "prod");
        assert_eq!(edited.icon.as_deref(), Some("brand/linux"));
        assert_eq!(edited.command, "ssh -t -p 2200 box");
    }

    impl Fields {
        fn with_name(mut self, name: &str) -> Self {
            self.name = name.into();
            self
        }
    }
}
