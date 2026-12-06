//! A qué proyecto pertenece un contenedor.
//!
//! Precedencia:
//! 1. Asignación guardada: el proceso del CLI que lo creó se vio colgando de
//!    una pestaña del proyecto ([`crate::correlate`]) o el usuario lo asignó
//!    a mano.
//! 2. `com.docker.compose.project.working_dir` (o sus `config_files`) dentro
//!    de la raíz: la carpeta desde la que se ejecutó Compose.
//! 3. Un bind mount con origen dentro de la raíz.
//!
//! Las rutas se comparan normalizadas: `C:\x`, `/mnt/c/x`,
//! `/run/desktop/mnt/host/c/x` y `\\wsl$\Distro\x` se reconocen entre sí. Si
//! varias raíces encajan, gana la más profunda.

use crate::Container;

/// Por qué un contenedor pertenece a un proyecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerSource {
    /// Asignación guardada (proceso observado o manual).
    Assigned,
    /// Carpeta de Compose.
    Compose,
    /// Bind mount.
    Mount,
}

/// Raíz de un proyecto con su ruta ya normalizada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root<K> {
    /// Clave del proyecto.
    pub key: K,
    normalized: String,
}

impl<K> Root<K> {
    /// Raíz desde una ruta nativa o POSIX.
    pub fn new(key: K, path: &str) -> Self {
        Self {
            key,
            normalized: normalize(path),
        }
    }
}

/// Prefijos de montaje que apuntan a una unidad de Windows.
const DRIVE_PREFIXES: &[&str] = &["/run/desktop/mnt/host/", "/host_mnt/", "/mnt/"];
/// Prefijos UNC de las distros WSL vistas desde Windows.
const WSL_UNC_PREFIXES: &[&str] = &["//wsl$/", "//wsl.localhost/"];

/// Ruta comparable: `/` como separador, sin `/` final, unidades como `c:/…`
/// en minúsculas (Windows no distingue mayúsculas).
pub fn normalize(path: &str) -> String {
    let mut path = path.trim().replace('\\', "/");
    for prefix in WSL_UNC_PREFIXES {
        if path.to_ascii_lowercase().starts_with(prefix) {
            // `//wsl$/Ubuntu/home/x` → `/home/x`.
            let rest = &path[prefix.len()..];
            path = rest
                .find('/')
                .map_or_else(|| "/".to_owned(), |i| rest[i..].to_owned());
            break;
        }
    }
    for prefix in DRIVE_PREFIXES {
        if let Some(rest) = path.strip_prefix(prefix) {
            let mut chars = rest.chars();
            if let (Some(drive), next) = (chars.next(), chars.next())
                && drive.is_ascii_alphabetic()
                && matches!(next, None | Some('/'))
            {
                path = format!("{drive}:/{}", rest.get(2..).unwrap_or(""));
                break;
            }
        }
    }
    let is_drive =
        path.len() >= 2 && path.as_bytes()[0].is_ascii_alphabetic() && path.as_bytes()[1] == b':';
    if is_drive {
        path = path.to_lowercase();
    }
    while path.len() > 1 && path.ends_with('/') && !(is_drive && path.len() == 3) {
        path.pop();
    }
    path
}

/// `path` es la raíz o está dentro de ella (rutas ya normalizadas).
fn within(path: &str, root: &str) -> bool {
    if root.is_empty() {
        return false;
    }
    path == root
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/') || root.ends_with('/'))
}

/// Raíz más profunda que contiene `path`.
fn deepest<'r, K>(path: &str, roots: &'r [Root<K>]) -> Option<&'r Root<K>> {
    let path = normalize(path);
    roots
        .iter()
        .filter(|root| within(&path, &root.normalized))
        .max_by_key(|root| root.normalized.len())
}

/// Proyecto cuya raíz (la más profunda) contiene `path`, nativa o POSIX.
/// Lo usan también otras vistas (directorio de trabajo de un proceso).
pub fn owner_of_path<K: Copy>(path: &str, roots: &[Root<K>]) -> Option<K> {
    deepest(path, roots).map(|root| root.key)
}

/// Proyecto del contenedor según la precedencia del módulo.
pub fn resolve<K: Copy + PartialEq>(
    container: &Container,
    roots: &[Root<K>],
    assigned: Option<K>,
) -> Option<(K, OwnerSource)> {
    if let Some(key) = assigned
        && roots.iter().any(|root| root.key == key)
    {
        return Some((key, OwnerSource::Assigned));
    }
    if let Some(compose) = &container.compose {
        let by_dir = compose
            .working_dir
            .as_deref()
            .and_then(|dir| deepest(dir, roots));
        let by_file = || {
            compose
                .config_files
                .iter()
                .find_map(|file| deepest(file, roots))
        };
        if let Some(root) = by_dir.or_else(by_file) {
            return Some((root.key, OwnerSource::Compose));
        }
    }
    container
        .binds
        .iter()
        .filter_map(|source| deepest(source, roots))
        .max_by_key(|root| root.normalized.len())
        .map(|root| (root.key, OwnerSource::Mount))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ComposeInfo, ContainerState};

    fn container() -> Container {
        Container {
            id: "id".into(),
            name: "x".into(),
            image: "img".into(),
            state: ContainerState::Running,
            exit_code: None,
            health: None,
            created: None,
            ports: Vec::new(),
            binds: Vec::new(),
            compose: None,
        }
    }

    #[test]
    fn normalizes_windows_wsl_and_desktop_paths() {
        assert_eq!(normalize("C:\\Proyectos\\Shop\\"), "c:/proyectos/shop");
        assert_eq!(normalize("/mnt/c/Proyectos/Shop"), "c:/proyectos/shop");
        assert_eq!(
            normalize("/run/desktop/mnt/host/c/Proyectos/Shop"),
            "c:/proyectos/shop"
        );
        assert_eq!(normalize("/host_mnt/d"), "d:/");
        assert_eq!(
            normalize("\\\\wsl$\\Ubuntu\\home\\ana\\app"),
            "/home/ana/app"
        );
        assert_eq!(normalize("//wsl.localhost/Ubuntu/home/ana/"), "/home/ana");
        // Una carpeta llamada `/mnt/data` no es una unidad.
        assert_eq!(normalize("/mnt/data/x"), "/mnt/data/x");
        assert_eq!(normalize("/home/Ana/App"), "/home/Ana/App");
    }

    #[test]
    fn owner_of_path_picks_the_deepest_root() {
        let roots = [
            Root::new(1, r"C:\Proyectos"),
            Root::new(2, r"C:\Proyectos\Shop"),
        ];
        assert_eq!(owner_of_path(r"C:\Proyectos\Shop\web", &roots), Some(2));
        assert_eq!(owner_of_path(r"c:\proyectos\otro", &roots), Some(1));
        assert_eq!(owner_of_path(r"C:\Windows", &roots), None);
    }

    #[test]
    fn within_respects_segment_boundaries() {
        assert!(within("c:/a/b", "c:/a"));
        assert!(within("c:/a", "c:/a"));
        assert!(!within("c:/ab", "c:/a"));
        assert!(within("c:/x", "c:/"));
    }

    #[test]
    fn compose_working_dir_wins_over_mounts() {
        let roots = [Root::new(1, "C:\\shop"), Root::new(2, "C:\\other")];
        let mut c = container();
        c.binds = vec!["C:\\other\\data".into()];
        c.compose = Some(ComposeInfo {
            project: "shop".into(),
            service: "web".into(),
            working_dir: Some("/mnt/c/shop".into()),
            config_files: Vec::new(),
        });
        assert_eq!(resolve(&c, &roots, None), Some((1, OwnerSource::Compose)));
    }

    #[test]
    fn assignment_wins_when_project_exists() {
        let roots = [Root::new(1, "C:\\shop"), Root::new(2, "C:\\other")];
        let mut c = container();
        c.binds = vec!["C:\\shop".into()];
        assert_eq!(
            resolve(&c, &roots, Some(2)),
            Some((2, OwnerSource::Assigned))
        );
        // Un proyecto que ya no existe no cuenta.
        assert_eq!(resolve(&c, &roots, Some(9)), Some((1, OwnerSource::Mount)));
    }

    #[test]
    fn deepest_root_wins_and_unknown_is_none() {
        let roots = [Root::new(1, "C:\\work"), Root::new(2, "C:\\work\\api")];
        let mut c = container();
        c.binds = vec!["C:\\work\\api\\src".into()];
        assert_eq!(resolve(&c, &roots, None), Some((2, OwnerSource::Mount)));
        c.binds = vec!["/var/run/docker.sock".into()];
        assert_eq!(resolve(&c, &roots, None), None);
    }

    #[test]
    fn compose_config_files_are_a_fallback() {
        let roots = [Root::new(1, "/home/ana/shop")];
        let mut c = container();
        c.compose = Some(ComposeInfo {
            project: "shop".into(),
            service: "web".into(),
            working_dir: None,
            config_files: vec!["/home/ana/shop/compose.yaml".into()],
        });
        assert_eq!(resolve(&c, &roots, None), Some((1, OwnerSource::Compose)));
    }
}
