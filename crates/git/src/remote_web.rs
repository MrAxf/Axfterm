//! Página web del remoto (GitHub, GitLab, Bitbucket…) a partir de su URL de
//! git, para abrir un commit en el navegador.

use crate::cli::{self, QUERY_TIMEOUT};
use crate::{GitError, Repo, sync};

/// Forja del remoto: decide la forma de la URL de un commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Forge {
    GitHub,
    GitLab,
    Bitbucket,
    /// Otro servidor: se prueba la forma de GitHub (Gitea, Forgejo…).
    Other,
}

/// Página web de un repositorio remoto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebRemote {
    /// `https://host/dueño/repo`.
    pub base: String,
    pub forge: Forge,
}

impl WebRemote {
    /// URL de un commit.
    pub fn commit_url(&self, id: &str) -> String {
        match self.forge {
            Forge::GitHub | Forge::Other => format!("{}/commit/{id}", self.base),
            Forge::GitLab => format!("{}/-/commit/{id}", self.base),
            Forge::Bitbucket => format!("{}/commits/{id}", self.base),
        }
    }

    /// Texto del enlace.
    pub fn label(&self) -> &'static str {
        match self.forge {
            Forge::GitHub => "Abrir en GitHub",
            Forge::GitLab => "Abrir en GitLab",
            Forge::Bitbucket => "Abrir en Bitbucket",
            Forge::Other => "Abrir en el remoto",
        }
    }
}

/// Página web de una URL de git (`git@host:o/r.git`,
/// `ssh://git@host:22/o/r.git`, `https://user@host/o/r.git`). `None` si no
/// es de red (ruta local, `file://`).
pub fn web_remote(url: &str) -> Option<WebRemote> {
    let url = url.trim();
    let (host, path) = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("ssh://"))
        .or_else(|| url.strip_prefix("git://"))
    {
        rest.split_once('/')?
    } else {
        // Forma scp: `usuario@host:ruta`.
        let (host, path) = url.split_once(':')?;
        if host.contains('/') || host.contains('\\') || host.len() == 1 {
            // Ruta local o letra de unidad de Windows.
            return None;
        }
        (host, path)
    };
    // Sin usuario ni puerto.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    let path = path
        .trim_matches('/')
        .trim_end_matches(".git")
        .trim_end_matches('/');
    if host.is_empty() || path.is_empty() {
        return None;
    }
    let forge = if host.contains("github") {
        Forge::GitHub
    } else if host.contains("gitlab") {
        Forge::GitLab
    } else if host.contains("bitbucket") {
        Forge::Bitbucket
    } else {
        Forge::Other
    };
    // `ssh.github.com` (puerto 443) sirve la web en `github.com`.
    let host = host.strip_prefix("ssh.").unwrap_or(&host).to_owned();
    Some(WebRemote {
        base: format!("https://{host}/{path}"),
        forge,
    })
}

/// Remoto del upstream (`origin/main` → `origin`) o, sin upstream, el que
/// se usaría para publicar.
fn remote_name(repo: &Repo, upstream: Option<&str>) -> Result<Option<String>, GitError> {
    if let Some((remote, _)) = upstream.and_then(|upstream| upstream.split_once('/')) {
        return Ok(Some(remote.to_owned()));
    }
    let remotes = sync::remotes(repo)?;
    Ok(sync::pick_remote(&remotes).map(str::to_owned))
}

/// Página web del remoto del repo, si tiene uno de red.
pub fn read(repo: &Repo, upstream: Option<&str>) -> Result<Option<WebRemote>, GitError> {
    let Some(name) = remote_name(repo, upstream)? else {
        return Ok(None);
    };
    let url = cli::run_text(repo, &["remote", "get-url", &name], QUERY_TIMEOUT)?;
    Ok(web_remote(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(url: &str) -> Option<String> {
        web_remote(url).map(|remote| remote.base)
    }

    #[test]
    fn normalizes_common_url_forms() {
        let expected = Some("https://github.com/o/r".to_owned());
        assert_eq!(base("https://github.com/o/r.git"), expected);
        assert_eq!(base("https://user@github.com/o/r"), expected);
        assert_eq!(base("git@github.com:o/r.git"), expected);
        assert_eq!(base("ssh://git@github.com:22/o/r.git"), expected);
        assert_eq!(base("ssh://git@ssh.github.com:443/o/r.git\n"), expected);
        assert_eq!(
            base("git@gitlab.com:grupo/sub/r.git"),
            Some("https://gitlab.com/grupo/sub/r".to_owned())
        );
    }

    #[test]
    fn local_remotes_have_no_web() {
        assert_eq!(web_remote("C:\\repos\\r.git"), None);
        assert_eq!(web_remote("C:/repos/r.git"), None);
        assert_eq!(web_remote("/srv/git/r.git"), None);
        assert_eq!(web_remote("../r"), None);
    }

    #[test]
    fn commit_urls_and_labels_by_forge() {
        let github = web_remote("git@github.com:o/r.git");
        assert_eq!(
            github.as_ref().map(|remote| remote.commit_url("abc")),
            Some("https://github.com/o/r/commit/abc".to_owned())
        );
        assert_eq!(github.map(|remote| remote.label()), Some("Abrir en GitHub"));
        let gitlab = web_remote("https://gitlab.example.com/g/r");
        assert_eq!(
            gitlab.map(|remote| remote.commit_url("abc")),
            Some("https://gitlab.example.com/g/r/-/commit/abc".to_owned())
        );
        let bitbucket = web_remote("git@bitbucket.org:o/r.git");
        assert_eq!(
            bitbucket.map(|remote| remote.commit_url("abc")),
            Some("https://bitbucket.org/o/r/commits/abc".to_owned())
        );
        assert_eq!(
            web_remote("https://git.example.com/o/r").map(|remote| remote.forge),
            Some(Forge::Other)
        );
    }
}
