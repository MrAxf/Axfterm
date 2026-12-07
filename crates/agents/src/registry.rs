//! Registro de agentes: una tabla de [`AgentSpec`] con los integrados y los
//! definidos por el usuario.
//!
//! Todo el conocimiento de dominio sobre un agente (binarios, marcadores de
//! script, ayudantes, reanudación, formato del id de sesión, pistas de título
//! y peculiaridades de asentamiento) es dato de su `AgentSpec`. Ningún otro
//! módulo nombra agentes concretos.

mod builtin;

use std::sync::Arc;

use crate::kind::AgentKind;
use crate::title::TitleRule;

/// Icono por defecto de un agente del usuario sin icono propio.
pub const DEFAULT_AGENT_ICON: &str = "generic/agent";

/// Validador del id de sesión reanudable que reporta un agente por OSC 7501.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SessionIdFormat {
    /// El agente no tiene ids reanudables (o no se conocen).
    #[default]
    None,
    /// `ses_` + 23–28 caracteres alfanuméricos o `_` (OpenCode).
    OpenCodeSes,
    /// UUID canónico `8-4-4-4-12` en hexadecimal.
    Uuid,
    /// Cualquier token sin espacios de 1–128 caracteres alfanuméricos, `-`,
    /// `_` o `.` (agentes del usuario, cuyo formato no se conoce).
    Token,
}

impl SessionIdFormat {
    /// `true` si `id` tiene el formato. Se rechaza cualquier otro valor (por
    /// ejemplo el registro sintético `opencode`) antes de construir un comando.
    pub fn accepts(self, id: &str) -> bool {
        let id = id.trim();
        match self {
            Self::None => false,
            Self::OpenCodeSes => {
                let Some(suffix) = id.strip_prefix("ses_") else {
                    return false;
                };
                (27..=32).contains(&id.len())
                    && suffix
                        .chars()
                        .all(|character| character.is_ascii_alphanumeric() || character == '_')
            }
            Self::Uuid => {
                id.len() == 36
                    && id.chars().enumerate().all(|(index, character)| {
                        if matches!(index, 8 | 13 | 18 | 23) {
                            character == '-'
                        } else {
                            character.is_ascii_hexdigit()
                        }
                    })
            }
            Self::Token => {
                (1..=128).contains(&id.len())
                    && id.chars().all(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
                    })
            }
        }
    }
}

/// Peculiaridades de asentamiento de un agente, como datos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SettleQuirks {
    /// Un `idle`/`clear` OSC tras un `working` OSC cierra el turno como
    /// `Finished` (OpenCode 2 no emite `done`).
    pub report_idle_finishes_work: bool,
    /// Un `idle`/`clear` OSC conserva un `Finished` pendiente hasta que el
    /// usuario lo vea (OpenCode repite `idle` en el registro raíz).
    pub report_idle_keeps_finished: bool,
    /// Un título `Idle` tras un título `Working` cierra el turno como
    /// `Finished`.
    pub title_idle_finishes_work: bool,
}

/// Definición completa de un agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSpec {
    /// Id estable.
    pub id: AgentKind,
    /// Etiqueta visible.
    pub label: String,
    /// Id del icono (`brand/claude`); la UI lo resuelve a un asset.
    pub icon: String,
    /// Comando base para lanzar el agente (sin override de perfil).
    pub command: String,
    /// Nombres de ejecutable, comparados con el nombre base del proceso en
    /// minúsculas y sin `.exe`.
    pub binaries: Vec<String>,
    /// Subcadenas de argv que delatan el CLI cuando corre sobre un runtime
    /// (`node`, `bun`, `deno`, `python`). Se comparan por segmentos de ruta.
    pub script_markers: Vec<String>,
    /// Procesos ayudantes que nunca cuentan como agente.
    pub helpers: Vec<String>,
    /// Valores de `app` en OSC 7501 que identifican al agente.
    pub app_aliases: Vec<String>,
    /// Argumentos para reanudar la última sesión; vacío = no reanudable.
    pub resume_args: Vec<String>,
    /// Argumentos para reanudar una sesión concreta; `{id}` se sustituye.
    pub resume_session_args: Vec<String>,
    /// Formato de los ids de sesión reanudables.
    pub session_id: SessionIdFormat,
    /// Pistas sobre el título de la ventana.
    pub title_hints: Vec<TitleRule>,
    /// Peculiaridades de asentamiento.
    pub quirks: SettleQuirks,
    /// Se ofrece en los accesos para abrirlo; si no, solo se detecta.
    pub launchable: bool,
    /// Prefijos de la fila donde el usuario escribe en la TUI del agente
    /// (`>` en Claude, `›` en Codex), una vez quitados los bordes de caja.
    /// Sirven para recuperar el texto sin enviar al cerrar la app.
    pub input_markers: Vec<String>,
    /// Variables de entorno `(nombre, valor)` que el shell de cada pestaña
    /// debe tener para que el agente arranque como se espera (Claude Code a
    /// pantalla completa). Vacío en los agentes del usuario.
    pub env: Vec<(String, String)>,
}

impl AgentSpec {
    /// Id de sesión que trae una línea de comandos según
    /// `resume_session_args` (`--resume <id>`, `--resume=<id>`,
    /// `resume <id>`), validado con [`Self::session_id`].
    pub fn session_from_argv(&self, argv: &[String]) -> Option<String> {
        let slot = self
            .resume_session_args
            .iter()
            .position(|arg| arg.contains("{id}"))?;
        let template = &self.resume_session_args[slot];
        let (prefix, suffix) = template.split_once("{id}")?;
        let fixed = &self.resume_session_args[..slot];
        // El binario va en argv[0]; las opciones pueden ir en cualquier orden.
        for start in 1..argv.len() {
            let Some(window) = argv.get(start..start + fixed.len() + 1) else {
                break;
            };
            let matches_fixed = window
                .iter()
                .zip(fixed)
                .all(|(argument, expected)| argument == expected);
            if !matches_fixed {
                continue;
            }
            let candidate = &window[fixed.len()];
            let Some(id) = candidate
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(suffix))
            else {
                continue;
            };
            if self.session_id.accepts(id) {
                return Some(id.trim().to_owned());
            }
        }
        None
    }

    /// `true` si `id` es un id de sesión reanudable de este agente.
    pub fn is_resumable_session_id(&self, id: &str) -> bool {
        self.session_id.accepts(id)
    }

    /// Línea para abrir el agente; `base` es el override del perfil.
    pub fn launch_command(&self, base: Option<&str>) -> String {
        self.base_command(base).to_owned()
    }

    /// Línea para reanudar el agente al reabrir una pestaña.
    ///
    /// Con un id de sesión válido y `resume_session_args` se abre esa sesión;
    /// si no, se usa `resume_args` (la última del directorio). `None` si el
    /// agente no admite reanudación.
    pub fn resume_command(&self, base: Option<&str>, session: Option<&str>) -> Option<String> {
        let base = self.base_command(base);
        let session = session
            .map(str::trim)
            .filter(|id| !self.resume_session_args.is_empty() && self.session_id.accepts(id));
        let args: Vec<String> = match session {
            Some(id) => self
                .resume_session_args
                .iter()
                .map(|arg| arg.replace("{id}", id))
                .collect(),
            None if !self.resume_args.is_empty() => self.resume_args.clone(),
            None => return None,
        };
        Some(format!("{base} {}", args.join(" ")))
    }

    fn base_command<'a>(&'a self, base: Option<&'a str>) -> &'a str {
        base.map(str::trim)
            .filter(|command| !command.is_empty())
            .unwrap_or(self.command.as_str())
    }

    fn knows_name(&self, name: &str) -> bool {
        self.id == name
            || self.binaries.iter().any(|binary| binary == name)
            || self.app_aliases.iter().any(|alias| alias == name)
    }
}

/// Agente definido por el usuario. La app lo construye desde la config; no
/// depende de `serde`. Los campos vacíos toman valores razonables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomAgentSpec {
    /// Id estable; si coincide con uno integrado, lo reemplaza.
    pub id: String,
    /// Etiqueta visible; por defecto, el id.
    pub label: Option<String>,
    /// Id de icono; por defecto [`DEFAULT_AGENT_ICON`].
    pub icon: Option<String>,
    /// Comando base; por defecto, el primer binario o el id.
    pub command: Option<String>,
    /// Ver [`AgentSpec::binaries`].
    pub binaries: Vec<String>,
    /// Ver [`AgentSpec::script_markers`].
    pub script_markers: Vec<String>,
    /// Ver [`AgentSpec::helpers`].
    pub helpers: Vec<String>,
    /// Ver [`AgentSpec::app_aliases`].
    pub app_aliases: Vec<String>,
    /// Ver [`AgentSpec::resume_args`].
    pub resume_args: Vec<String>,
    /// Ver [`AgentSpec::resume_session_args`].
    pub resume_session_args: Vec<String>,
    /// Ver [`AgentSpec::session_id`].
    pub session_id: SessionIdFormat,
    /// Ver [`AgentSpec::title_hints`].
    pub title_hints: Vec<TitleRule>,
    /// Ver [`AgentSpec::quirks`].
    pub quirks: SettleQuirks,
}

impl CustomAgentSpec {
    /// Normaliza a un `AgentSpec`; `None` si el id está vacío.
    fn into_spec(self) -> Option<AgentSpec> {
        let id = AgentKind::new(&self.id);
        if id.as_str().is_empty() {
            return None;
        }
        let binaries = normalize_names(self.binaries);
        let command = self
            .command
            .map(|command| command.trim().to_owned())
            .filter(|command| !command.is_empty())
            .or_else(|| binaries.first().cloned())
            .unwrap_or_else(|| id.as_str().to_owned());
        Some(AgentSpec {
            label: non_empty(self.label).unwrap_or_else(|| id.as_str().to_owned()),
            icon: non_empty(self.icon).unwrap_or_else(|| DEFAULT_AGENT_ICON.to_owned()),
            command,
            binaries,
            script_markers: normalize_markers(self.script_markers),
            helpers: normalize_names(self.helpers),
            app_aliases: normalize_names(self.app_aliases),
            resume_args: self.resume_args,
            resume_session_args: self.resume_session_args,
            session_id: self.session_id,
            title_hints: self.title_hints,
            quirks: self.quirks,
            launchable: true,
            input_markers: Vec::new(),
            env: Vec::new(),
            id,
        })
    }
}

/// Tabla de agentes conocidos, en el orden estable de la UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRegistry {
    specs: Vec<Arc<AgentSpec>>,
}

impl Default for AgentRegistry {
    /// Solo los agentes integrados.
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl AgentRegistry {
    /// Integrados más los del usuario. Un agente del usuario con el id de uno
    /// integrado (o de otro anterior) lo reemplaza en su posición; los nuevos
    /// van al final. Los de id vacío se ignoran.
    pub fn new(custom: Vec<CustomAgentSpec>) -> Self {
        let mut specs: Vec<Arc<AgentSpec>> = builtin::specs().into_iter().map(Arc::new).collect();
        for spec in custom.into_iter().filter_map(CustomAgentSpec::into_spec) {
            match specs.iter_mut().find(|known| known.id == spec.id) {
                Some(slot) => *slot = Arc::new(spec),
                None => specs.push(Arc::new(spec)),
            }
        }
        Self { specs }
    }

    /// Todos los agentes, en orden de UI.
    pub fn specs(&self) -> &[Arc<AgentSpec>] {
        &self.specs
    }

    /// Agente por id.
    pub fn get(&self, kind: &AgentKind) -> Option<&Arc<AgentSpec>> {
        self.specs.iter().find(|spec| spec.id == *kind)
    }

    /// Agente por un nombre libre: id, binario o alias de `app`. Sirve para la
    /// clave de `session.json` y para el `app` de OSC 7501.
    pub fn lookup(&self, name: &str) -> Option<&Arc<AgentSpec>> {
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return None;
        }
        self.specs
            .iter()
            .find(|spec| spec.id == name.as_str())
            .or_else(|| self.specs.iter().find(|spec| spec.knows_name(&name)))
    }

    /// Variables de entorno de todos los agentes para el shell de una
    /// pestaña, sin repetir nombre (gana el primer agente que la declara).
    pub fn tab_env(&self) -> Vec<(String, String)> {
        let mut env: Vec<(String, String)> = Vec::new();
        for (name, value) in self.specs.iter().flat_map(|spec| &spec.env) {
            if !env.iter().any(|(known, _)| known == name) {
                env.push((name.clone(), value.clone()));
            }
        }
        env
    }

    /// `true` si algún agente declara `name` como proceso ayudante.
    pub(crate) fn is_helper(&self, stem: &str) -> bool {
        self.specs
            .iter()
            .any(|spec| spec.helpers.iter().any(|helper| helper == stem))
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Nombres de proceso: minúsculas, sin `.exe`, sin vacíos.
fn normalize_names(names: Vec<String>) -> Vec<String> {
    names
        .into_iter()
        .map(|name| crate::process::stem(&name))
        .filter(|name| !name.is_empty())
        .collect()
}

/// Marcadores: minúsculas y barras normales.
fn normalize_markers(markers: Vec<String>) -> Vec<String> {
    markers
        .into_iter()
        .map(|marker| marker.trim().replace('\\', "/").to_ascii_lowercase())
        .filter(|marker| !marker.is_empty())
        .collect()
}

#[cfg(test)]
mod tests;
