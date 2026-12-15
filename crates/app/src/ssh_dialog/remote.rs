//! Carpetas de una máquina remota por SSH, para el explorador del diálogo.
//!
//! El OpenSSH de Windows no admite `ControlMaster`: cada `ssh` nuevo vuelve a
//! autenticarse. Por eso se abre **una** sesión (`ssh -T … sh`) que vive lo
//! que el explorador y recibe las órdenes por su entrada estándar. Tras cada
//! orden se imprime una marca con su código de salida; lo anterior a la marca
//! es la respuesta, y lo que imprima el arranque del shell remoto se descarta
//! esperando a una marca inicial. Contraseña y passphrase llegan al modal por
//! askpass (el entorno lo pone el modelo); nunca pasan por aquí.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axf_config::SshTarget;

use crate::folder_browser::{FolderSource, finish_names};
use crate::posix::quote;

/// Espera máxima a que la sesión quede lista: incluye teclear la contraseña.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Espera máxima de una orden una vez conectados.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);
/// Tope defensivo de líneas por respuesta y de subcarpetas.
const MAX_LINES: usize = 20_000;
/// Bytes finales de stderr que se guardan para explicar un fallo.
const STDERR_TAIL: usize = 4096;
/// Prefijo de las marcas de fin de orden.
const MARKER: &str = "__AXF_";

/// Argumentos de `ssh` para la sesión de exploración: sin terminal (`-T`),
/// con el puerto y la clave del perfil y `sh` como orden remota.
pub(crate) fn browse_args(target: &SshTarget) -> Vec<String> {
    let mut args = vec![
        "-T".to_owned(),
        "-o".to_owned(),
        "ConnectTimeout=20".to_owned(),
    ];
    if let Some(port) = target.port {
        args.push("-p".to_owned());
        args.push(port.to_string());
    }
    if let Some(identity) = target.identity.as_deref() {
        args.push("-i".to_owned());
        args.push(identity.to_owned());
    }
    args.push("--".to_owned());
    args.push(target.destination());
    args.push("sh".to_owned());
    args
}

/// Orden que lista las subcarpetas de `dir`. Códigos: 2 si no existe, 3 si
/// no se puede leer.
fn list_script(dir: &str) -> String {
    format!(
        "d={}; if [ ! -d \"$d\" ]; then (exit 2); elif [ ! -r \"$d\" ] || [ ! -x \"$d\" ]; \
         then (exit 3); else ls -1ApL -- \"$d\" 2>/dev/null; (exit 0); fi",
        quote(dir)
    )
}

/// Orden que resuelve `dir` a su ruta canónica. Códigos: 2 si no existe,
/// 4 si no es una carpeta, otro si no se puede entrar.
fn probe_script(dir: &str) -> String {
    format!(
        "d={}; if [ ! -e \"$d\" ]; then (exit 2); elif [ ! -d \"$d\" ]; then (exit 4); \
         else cd -- \"$d\" 2>/dev/null && pwd -P; fi",
        quote(dir)
    )
}

/// Subcarpetas en la salida de `ls -1Ap`: las líneas que acaban en `/`.
fn parse_listing(lines: &[String]) -> Vec<String> {
    let names = lines
        .iter()
        .filter_map(|line| line.strip_suffix('/'))
        .map(str::to_owned)
        .collect();
    finish_names(names, MAX_LINES)
}

/// Explica un código de salida de las órdenes de arriba.
fn status_error(status: i32, dir: &str) -> String {
    match status {
        2 => format!("«{dir}» no existe"),
        3 => format!("Sin permiso para leer «{dir}»"),
        4 => format!("«{dir}» no es una carpeta"),
        _ => format!("No se pudo entrar en «{dir}»"),
    }
}

/// Lee si `line` es la marca de la orden `id` y devuelve su código.
fn marker_status(line: &str, id: u64) -> Option<i32> {
    let rest = line.strip_prefix(MARKER)?;
    let (found, status) = rest.split_once(':')?;
    (found.parse::<u64>().ok()? == id).then(|| status.trim().parse().unwrap_or(-1))
}

/// Últimas líneas útiles de stderr, para el mensaje de error.
fn explain(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    match lines.last() {
        Some(last) => (*last).to_owned(),
        None => "La conexión SSH se cerró".to_owned(),
    }
}

/// Sesión `sh` remota viva.
struct RemoteShell {
    stdin: ChildStdin,
    lines: Receiver<String>,
    stderr: Arc<Mutex<String>>,
    next: u64,
}

impl RemoteShell {
    /// Ejecuta `script` y devuelve sus líneas y su código de salida.
    fn run(&mut self, script: &str, timeout: Duration) -> Result<(Vec<String>, i32), String> {
        self.next += 1;
        let id = self.next;
        let text = format!("{script}\nprintf '\\n{MARKER}{id}:%d\\n' \"$?\"\n");
        self.stdin
            .write_all(text.as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|_| self.failure())?;
        let mut lines = Vec::new();
        loop {
            match self.lines.recv_timeout(timeout) {
                Ok(line) => {
                    if let Some(status) = marker_status(&line, id) {
                        // La marca empieza con un salto de línea propio.
                        if lines.last().is_some_and(String::is_empty) {
                            lines.pop();
                        }
                        return Ok((lines, status));
                    }
                    if lines.len() < MAX_LINES {
                        lines.push(line);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    return Err("El servidor SSH no responde".to_owned());
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.failure()),
            }
        }
    }

    fn failure(&self) -> String {
        explain(&self.stderr.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Carpetas de un perfil SSH. Conecta en la primera lectura.
pub(crate) struct SshSource {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    session: Mutex<Option<RemoteShell>>,
    /// Proceso aparte de la sesión para poder matarlo mientras se lee.
    child: Mutex<Option<Child>>,
    closed: Mutex<bool>,
    /// Mantiene vivo el token askpass de la exploración.
    _alive: Arc<()>,
}

impl SshSource {
    pub(crate) fn new(
        binary: &str,
        target: &SshTarget,
        env: Vec<(String, String)>,
        alive: Arc<()>,
    ) -> Self {
        let program = match binary.trim() {
            "" => "ssh".to_owned(),
            binary => binary.to_owned(),
        };
        Self {
            program,
            args: browse_args(target),
            env,
            session: Mutex::new(None),
            child: Mutex::new(None),
            closed: Mutex::new(false),
            _alive: alive,
        }
    }

    fn connect(&self) -> Result<RemoteShell, String> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("No se pudo ejecutar «{}»: {error}", self.program))?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            return Err("No se pudo abrir la sesión SSH".to_owned());
        };
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buffer = Vec::new();
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buffer);
                        let line = line.trim_end_matches(['\n', '\r']).to_owned();
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let tail = Arc::new(Mutex::new(String::new()));
        let writer = tail.clone();
        std::thread::spawn(move || {
            let mut stderr = stderr;
            let mut chunk = [0u8; 1024];
            while let Ok(read) = stderr.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                let mut tail = writer.lock().unwrap_or_else(PoisonError::into_inner);
                tail.push_str(&String::from_utf8_lossy(&chunk[..read]));
                if tail.len() > STDERR_TAIL {
                    let mut cut = tail.len() - STDERR_TAIL;
                    while !tail.is_char_boundary(cut) {
                        cut += 1;
                    }
                    tail.drain(..cut);
                }
            }
        });
        *self.child.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        let mut shell = RemoteShell {
            stdin,
            lines,
            stderr: tail,
            next: 0,
        };
        // Lo que imprima el arranque del shell remoto queda antes de esta
        // primera marca y se descarta.
        match shell.run("true", CONNECT_TIMEOUT) {
            Ok(_) => Ok(shell),
            Err(error) => {
                self.kill();
                Err(error)
            }
        }
    }

    /// Ejecuta en la sesión, conectando si no la hay. Si la sesión se cae,
    /// se suelta para que la siguiente llamada vuelva a conectar.
    fn run(&self, script: &str) -> Result<(Vec<String>, i32), String> {
        if *self.closed.lock().unwrap_or_else(PoisonError::into_inner) {
            return Err("Conexión cerrada".to_owned());
        }
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        let (shell, timeout) = match session.as_mut() {
            Some(shell) => (shell, COMMAND_TIMEOUT),
            None => (session.insert(self.connect()?), COMMAND_TIMEOUT),
        };
        let result = shell.run(script, timeout);
        if result.is_err() {
            *session = None;
            self.kill();
        }
        result
    }

    fn kill(&self) {
        if let Some(mut child) = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl FolderSource for SshSource {
    fn home(&self) -> Result<String, String> {
        let (lines, status) = self.run("cd ~ && pwd -P")?;
        match lines.last() {
            Some(home) if status == 0 && home.starts_with('/') => Ok(home.clone()),
            _ => Err("No se pudo leer el home remoto".to_owned()),
        }
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, String> {
        let (lines, status) = self.run(&list_script(dir))?;
        if status != 0 {
            return Err(status_error(status, dir));
        }
        Ok(parse_listing(&lines))
    }

    fn probe(&self, dir: &str) -> Result<String, String> {
        let (lines, status) = self.run(&probe_script(dir))?;
        match lines.last() {
            Some(root) if status == 0 && root.starts_with('/') => Ok(root.clone()),
            _ => Err(status_error(status, dir)),
        }
    }

    fn shutdown(&self) {
        *self.closed.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.kill();
    }
}

impl Drop for SshSource {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    #[test]
    fn browse_args_have_no_terminal_and_keep_port_key_and_destination() {
        let mut target = SshTarget::new("prod.example.com");
        target.user = Some("deploy".into());
        target.port = Some(2222);
        target.identity = Some("~/.ssh/id_ed25519".into());
        let args = browse_args(&target);
        assert!(!args.iter().any(|arg| arg == "-t"));
        assert_eq!(args.first().map(String::as_str), Some("-T"));
        assert_eq!(
            args[3..],
            lines(&[
                "-p",
                "2222",
                "-i",
                "~/.ssh/id_ed25519",
                "--",
                "deploy@prod.example.com",
                "sh"
            ])
        );
    }

    #[test]
    fn listing_keeps_directories_only() {
        let names = parse_listing(&lines(&["src/", "README.md", ".git/", "Docs/", "link"]));
        assert_eq!(names, lines(&[".git", "Docs", "src"]));
    }

    #[test]
    fn markers_match_only_their_command() {
        assert_eq!(marker_status("__AXF_3:0", 3), Some(0));
        assert_eq!(marker_status("__AXF_3:2", 3), Some(2));
        assert_eq!(marker_status("__AXF_2:0", 3), None);
        assert_eq!(marker_status("hola", 3), None);
    }

    #[test]
    fn scripts_quote_the_directory() {
        assert!(list_script("/srv/it's").contains(r"d='/srv/it'\''s';"));
        assert!(probe_script("/srv/x").contains("pwd -P"));
    }

    #[test]
    fn errors_explain_with_the_last_stderr_line() {
        assert_eq!(
            explain("Warning: algo\r\ndeploy@prod: Permission denied (publickey,password).\r\n"),
            "deploy@prod: Permission denied (publickey,password)."
        );
        assert_eq!(explain(""), "La conexión SSH se cerró");
    }
}
