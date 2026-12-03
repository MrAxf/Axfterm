use super::*;
use std::collections::{HashMap, HashSet};

/// Host falso: entorno, archivos existentes, registro y WSL inyectados.
#[derive(Default)]
struct FakeHost {
    vars: HashMap<String, OsString>,
    files: HashSet<PathBuf>,
    links: HashMap<PathBuf, PathBuf>,
    git: Option<PathBuf>,
    wsl: Option<Vec<String>>,
}

impl FakeHost {
    fn var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_owned(), value.into());
        self
    }

    fn file(mut self, path: &str) -> Self {
        self.files.insert(PathBuf::from(path));
        self
    }

    fn link(mut self, from: &str, to: &str) -> Self {
        self.links.insert(PathBuf::from(from), PathBuf::from(to));
        self
    }

    fn windows_base() -> Self {
        Self::default()
            .var("SystemRoot", r"C:\Windows")
            .var("ProgramFiles", r"C:\Program Files")
            .var("ProgramFiles(x86)", r"C:\Program Files (x86)")
            .var("LOCALAPPDATA", r"C:\Users\u\AppData\Local")
            .var("PATH", r"C:\Windows\System32;C:\Windows")
            .file(r"C:\Windows\System32\cmd.exe")
            .file(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
    }
}

impl DiscoveryHost for FakeHost {
    fn var(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).cloned()
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.contains(path)
    }

    fn canonicalize(&self, path: &Path) -> PathBuf {
        self.links
            .get(path)
            .cloned()
            .unwrap_or_else(|| path.to_path_buf())
    }

    fn git_install_path(&self) -> Option<PathBuf> {
        self.git.clone()
    }

    fn wsl_distros(&self) -> Result<Vec<String>, String> {
        self.wsl.clone().ok_or_else(|| "sin WSL".to_owned())
    }
}

fn ids(discovery: &Discovery) -> Vec<&str> {
    discovery
        .profiles
        .iter()
        .map(|detected| detected.profile.id.as_str())
        .collect()
}

fn profile<'a>(discovery: &'a Discovery, id: &str) -> &'a Profile {
    &discovery
        .profiles
        .iter()
        .find(|detected| detected.profile.id.as_str() == id)
        .expect("perfil presente")
        .profile
}

#[test]
fn system32_bash_is_never_git_bash() {
    // `bash.exe` en System32 y en PATH es el lanzador de WSL.
    let host = FakeHost::windows_base().file(r"C:\Windows\System32\bash.exe");
    let discovery = discover_with(Platform::Windows, &host);
    assert!(!ids(&discovery).contains(&"git-bash"));

    // Ni siquiera si el registro apunta allí.
    let mut host = FakeHost::windows_base()
        .file(r"C:\Windows\System32\bin\bash.exe")
        .file(r"C:\Windows\System32\bash.exe");
    host.git = Some(PathBuf::from(r"C:\Windows\System32"));
    let discovery = discover_with(Platform::Windows, &host);
    assert!(!ids(&discovery).contains(&"git-bash"));
    assert!(is_system32(Path::new(r"C:\WINDOWS\system32\bash.exe")));
    assert!(is_system32(Path::new(r"C:\Windows\SysWOW64\bash.exe")));
    assert!(!is_system32(Path::new(
        r"C:\Program Files\Git\bin\bash.exe"
    )));
}

#[test]
fn git_bash_prefers_the_registry_install_path() {
    let mut host = FakeHost::windows_base()
        .file(r"D:\Tools\Git\bin\bash.exe")
        .file(r"C:\Program Files\Git\bin\bash.exe");
    host.git = Some(PathBuf::from(r"D:\Tools\Git"));
    let discovery = discover_with(Platform::Windows, &host);
    let git = profile(&discovery, "git-bash");
    assert_eq!(git.command, r"D:\Tools\Git\bin\bash.exe --login -i");
    assert_eq!(git.icon.as_deref(), Some("brand/git"));
}

#[test]
fn git_bash_falls_back_to_known_folders() {
    let host = FakeHost::windows_base().file(r"C:\Users\u\AppData\Local\Programs\Git\bin\bash.exe");
    let discovery = discover_with(Platform::Windows, &host);
    assert_eq!(
        profile(&discovery, "git-bash").command,
        r"C:\Users\u\AppData\Local\Programs\Git\bin\bash.exe --login -i"
    );
}

#[test]
fn windows_table_order_and_default() {
    let host = FakeHost::windows_base()
        .var("PATH", r"C:\Windows\System32;C:\bin")
        .file(r"C:\Program Files\PowerShell\7\pwsh.exe")
        .file(r"C:\bin\nu.exe")
        .file(r"C:\msys64\usr\bin\fish.exe");
    let discovery = discover_with(Platform::Windows, &host);
    assert_eq!(
        ids(&discovery),
        vec!["pwsh", "powershell", "cmd", "msys2-fish", "nu"]
    );
    assert_eq!(discovery.default_profile().as_str(), "pwsh");
    assert_eq!(
        profile(&discovery, "pwsh").command,
        r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#
    );
    assert_eq!(
        profile(&discovery, "msys2-fish").command,
        r"C:\msys64\usr\bin\fish.exe -l"
    );
    assert_eq!(
        profile(&discovery, "msys2-fish").icon.as_deref(),
        Some("brand/fish")
    );
    for detected in &discovery.profiles {
        assert!(detected.profile.command_line().is_ok());
    }
}

#[test]
fn pwsh_on_path_wins_over_program_files() {
    let host = FakeHost::windows_base()
        .var("PATH", r"C:\scoop\shims")
        .file(r"C:\scoop\shims\pwsh.exe")
        .file(r"C:\Program Files\PowerShell\7\pwsh.exe");
    let discovery = discover_with(Platform::Windows, &host);
    assert_eq!(
        profile(&discovery, "pwsh").command,
        r"C:\scoop\shims\pwsh.exe -NoLogo"
    );
}

#[test]
fn default_prefers_powershell_then_git_bash() {
    let discovery = discover_with(Platform::Windows, &FakeHost::windows_base());
    assert_eq!(discovery.default_profile().as_str(), "powershell");
    let host = FakeHost::default()
        .var("ProgramFiles", r"C:\Program Files")
        .file(r"C:\Program Files\Git\bin\bash.exe")
        .file(r"C:\msys64\usr\bin\bash.exe");
    let discovery = discover_with(Platform::Windows, &host);
    assert_eq!(ids(&discovery), vec!["git-bash", "msys2-bash"]);
    assert_eq!(discovery.default_profile().as_str(), "git-bash");
}

#[test]
fn wsl_distros_become_profiles_without_docker() {
    let mut host = FakeHost::windows_base().file(r"C:\Windows\System32\wsl.exe");
    host.wsl = Some(vec![
        "Ubuntu".into(),
        "docker-desktop".into(),
        "docker-desktop-data".into(),
        "Debian".into(),
    ]);
    let discovery = discover_with(Platform::Windows, &host);
    assert_eq!(
        ids(&discovery),
        vec!["powershell", "cmd", "wsl-ubuntu", "wsl-debian"]
    );
    let ubuntu = &discovery.profiles[2];
    assert_eq!(ubuntu.profile.command, "wsl.exe -d Ubuntu");
    assert_eq!(ubuntu.profile.icon.as_deref(), Some("brand/ubuntu"));
    assert_eq!(
        ubuntu.executable.as_deref(),
        Some(Path::new(r"C:\Windows\System32\wsl.exe"))
    );
}

#[test]
fn empty_system_falls_back() {
    let discovery = discover_with(Platform::Windows, &FakeHost::default());
    assert_eq!(discovery.profiles.len(), 1);
    assert_eq!(
        discovery.default_profile(),
        discovery.profiles[0].profile.id
    );
}

#[test]
fn unix_login_shell_goes_first_and_dedupes() {
    let host = FakeHost::default()
        .var("SHELL", "/usr/bin/zsh")
        .var("PATH", "/usr/local/bin:/usr/bin:/bin")
        .file("/usr/bin/zsh")
        .file("/usr/bin/bash")
        .file("/bin/bash")
        .file("/usr/local/bin/fish")
        .file("/bin/sh")
        .link("/bin/bash", "/usr/bin/bash")
        .link("/bin/sh", "/usr/bin/bash");
    let discovery = discover_with(Platform::Unix, &host);
    // `sh` apunta al mismo ejecutable que `bash`: se descarta.
    assert_eq!(ids(&discovery), vec!["zsh", "bash", "fish"]);
    assert_eq!(profile(&discovery, "zsh").command, "/usr/bin/zsh");
    assert_eq!(
        profile(&discovery, "fish").icon.as_deref(),
        Some("brand/fish")
    );
    assert_eq!(discovery.default_profile().as_str(), "zsh");
}

#[test]
fn unknown_unix_login_shell_gets_a_slug_id() {
    let host = FakeHost::default()
        .var("SHELL", "/opt/elvish/bin/elvish")
        .file("/opt/elvish/bin/elvish")
        .file("/bin/sh");
    let discovery = discover_with(Platform::Unix, &host);
    assert_eq!(ids(&discovery), vec!["elvish", "sh"]);
    assert_eq!(profile(&discovery, "elvish").name, "elvish");
}

#[test]
fn real_discovery_returns_valid_profiles() {
    let discovery = discover_with(Platform::current(), &RealWithoutWsl);
    assert!(!discovery.profiles.is_empty());
    for detected in &discovery.profiles {
        assert!(detected.profile.id.is_valid_slug());
        assert!(detected.profile.command_line().is_ok());
    }
}

/// Sistema real sin lanzar `wsl.exe` (tests rápidos y deterministas).
struct RealWithoutWsl;

impl DiscoveryHost for RealWithoutWsl {
    fn var(&self, name: &str) -> Option<OsString> {
        SystemHost.var(name)
    }

    fn is_file(&self, path: &Path) -> bool {
        SystemHost.is_file(path)
    }

    fn git_install_path(&self) -> Option<PathBuf> {
        SystemHost.git_install_path()
    }

    fn wsl_distros(&self) -> Result<Vec<String>, String> {
        Err("omitido en tests".into())
    }
}
