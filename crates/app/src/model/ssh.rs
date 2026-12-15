//! Perfiles SSH guardados en `config.toml` (`[[profiles]]` con
//! `[profiles.ssh]`): lectura agrupada para los menús, guardado del asistente
//! fuera del hilo de UI y etiquetas de los proyectos que los usan.

use std::sync::Arc;

use axf_config::{Profile, ProfileId};
use axf_ui::gpui::{Context, Task};

use crate::folder_browser::FolderSource;
use crate::ssh_dialog::SshSource;
use axf_workspace::ProjectHost;

use super::AppModel;

impl AppModel {
    /// Perfil por id.
    pub(crate) fn profile(&self, id: &ProfileId) -> Option<&Profile> {
        self.config.profile(id)
    }

    /// Perfiles que no son SSH, en el orden de `config.toml`.
    pub(crate) fn local_profiles(&self) -> impl Iterator<Item = &Profile> {
        self.config
            .profiles
            .iter()
            .filter(|profile| !profile.is_ssh())
    }

    /// Perfiles SSH guardados, en el orden de `config.toml`.
    pub(crate) fn ssh_profiles(&self) -> impl Iterator<Item = &Profile> {
        self.config
            .profiles
            .iter()
            .filter(|profile| profile.is_ssh())
    }

    /// Todos los perfiles en orden de menú: los locales y luego los SSH.
    pub(crate) fn profiles(&self) -> impl Iterator<Item = &Profile> {
        self.local_profiles().chain(self.ssh_profiles())
    }

    /// Etiqueta del host de un proyecto remoto: la distro WSL o, en SSH, el
    /// nombre del perfil (su id si ya no existe).
    pub(crate) fn host_label(&self, host: &ProjectHost) -> String {
        match host {
            ProjectHost::Ssh { profile } => self
                .profile(profile)
                .map_or_else(|| profile.to_string(), |profile| profile.name.clone()),
            other => other.label().to_owned(),
        }
    }

    /// Destino SSH legible (`user@host:puerto`) de un perfil.
    pub(crate) fn ssh_target_label(&self, profile: &ProfileId) -> Option<String> {
        let profile = self.profile(profile)?;
        match &profile.ssh {
            Some(target) => Some(target.label()),
            None => profile.ssh_host(),
        }
    }

    /// Sesión que explora las carpetas remotas de un perfil SSH, con sus
    /// prompts de login llevados al modal. Conecta en su primera lectura.
    pub(crate) fn ssh_browse_source(&mut self, id: &ProfileId) -> Option<Arc<dyn FolderSource>> {
        let target = self.profile(id)?.ssh.clone()?;
        let (env, alive) = self.askpass_browse_env(target.label());
        let source = SshSource::new(&self.config.ssh.binary, &target, env, alive);
        Some(Arc::new(source))
    }

    /// Guarda (añade o sustituye por id) un perfil SSH en `config.toml` en
    /// segundo plano y adopta la config resultante. Devuelve su id.
    pub(crate) fn save_ssh_profile(
        &mut self,
        profile: Profile,
        cx: &mut Context<'_, Self>,
    ) -> Task<Result<ProfileId, String>> {
        let path = self.paths.config.clone();
        let fallback = self.config.clone();
        let id = profile.id.clone();
        let write = cx.background_executor().spawn(async move {
            let text = axf_config::upsert_profile(&path, &fallback, &profile)
                .map_err(|error| error.to_string())?;
            let config = axf_config::parse_str(&text, &path.display().to_string())
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((text, config))
        });
        cx.spawn(async move |this, cx| {
            let (text, config) = write.await?;
            this.update(cx, |model, cx| model.adopt_saved(config, text, cx))
                .map_err(|error| error.to_string())?;
            Ok(id)
        })
    }
}
