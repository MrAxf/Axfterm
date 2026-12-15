//! Escritura de `config.toml` que conserva comentarios y orden.
//!
//! El documento se edita sobre el texto actual con `toml_edit`: solo se tocan
//! las secciones cuyo valor difiere del borrador base, y el resultado se
//! vuelve a parsear y comparar con el borrador antes de escribirse de forma
//! atómica. Si algo falla no se escribe nada.

use crate::error::ConfigError;
use crate::fs_util::write_atomic;
use crate::profiles::{Profile, ProfileId};
use crate::schema::{
    CONFIG_SCHEMA_VERSION, Config, CustomAgent, FileAction, FileRule, KeymapConfig, parse_str,
};
use std::collections::BTreeMap;
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

/// Texto actual de `config.toml` (`None` si no existe).
pub fn read_config_text(path: &Path) -> Result<Option<String>, ConfigError> {
    crate::schema::read_source(path)
}

/// Escribe `draft` sobre el archivo actual tocando solo lo que difiere de
/// `base`. Devuelve el texto escrito.
pub fn write_config(path: &Path, base: &Config, draft: &Config) -> Result<String, ConfigError> {
    draft.validate()?;
    let source = read_config_text(path)?;
    write_document(path, source.as_deref(), base, draft)
}

/// Como [`write_config`], pero solo si el archivo sigue siendo exactamente
/// `expected`. Cierra la carrera con un cambio externo.
pub fn write_config_checked(
    path: &Path,
    expected: &str,
    base: &Config,
    draft: &Config,
) -> Result<String, ConfigError> {
    draft.validate()?;
    let source = read_config_text(path)?;
    if source.as_deref().unwrap_or_default() != expected {
        return Err(ConfigError::Conflict {
            path: path.display().to_string(),
        });
    }
    write_document(path, source.as_deref(), base, draft)
}

/// Añade perfiles al final de `[[profiles]]` sin tocar el resto. Se omiten
/// los que repiten id o comando. Devuelve los ids añadidos.
pub fn append_profiles(path: &Path, new: &[Profile]) -> Result<Vec<ProfileId>, ConfigError> {
    let source = read_config_text(path)?.ok_or_else(|| ConfigError::Io {
        path: path.display().to_string(),
        message: "el archivo no existe".into(),
    })?;
    let current = parse_str(&source, &path.display().to_string())?;
    let mut draft = current.clone();
    let mut added = Vec::new();
    for profile in new {
        let command = profile.command.trim().to_lowercase();
        let duplicate = draft.profiles.iter().any(|existing| {
            existing.id == profile.id || existing.command.trim().to_lowercase() == command
        });
        if !duplicate {
            draft.profiles.push(profile.clone());
            added.push(profile.id.clone());
        }
    }
    if !added.is_empty() {
        draft.validate()?;
        write_document(path, Some(&source), &current, &draft)?;
    }
    Ok(added)
}

/// Añade `profile` al final de `[[profiles]]` o sustituye al que tiene su
/// id, sin tocar el resto. Para el asistente de perfiles SSH lanzado fuera
/// de Ajustes. Si el archivo no existe (por ejemplo, porque se apartó por
/// inválido), se crea a partir de `fallback`, la config que la app usa en
/// memoria. Devuelve el texto escrito.
pub fn upsert_profile(
    path: &Path,
    fallback: &Config,
    profile: &Profile,
) -> Result<String, ConfigError> {
    let Some(source) = read_config_text(path)? else {
        let mut draft = fallback.clone();
        draft.upsert_profile(profile.clone());
        draft.validate()?;
        return write_full(path, &draft);
    };
    let current = parse_str(&source, &path.display().to_string())?;
    let mut draft = current.clone();
    draft.upsert_profile(profile.clone());
    draft.validate()?;
    write_document(path, Some(&source), &current, &draft)
}

/// Escribe `config` entera en un archivo nuevo (sin comentarios que
/// conservar). Comprueba que se relee igual antes de escribir.
fn write_full(path: &Path, config: &Config) -> Result<String, ConfigError> {
    let mut serializable = config.clone();
    // El `command` de un perfil SSH se deriva al cargar: no se escribe.
    for profile in &mut serializable.profiles {
        if profile.ssh.is_some() {
            profile.command.clear();
        }
    }
    let text = toml::to_string(&serializable)
        .map_err(|error| ConfigError::field("config.toml", error.to_string()))?;
    let parsed = parse_str(&text, &path.display().to_string())?;
    if parsed != *config {
        return Err(ConfigError::field(
            "config.toml",
            "la escritura no refleja la configuración; no se aplicó nada",
        ));
    }
    write_atomic(path, text.as_bytes()).map_err(|error| ConfigError::io(path, &error))?;
    Ok(text)
}

fn write_document(
    path: &Path,
    source: Option<&str>,
    base: &Config,
    draft: &Config,
) -> Result<String, ConfigError> {
    let label = path.display().to_string();
    let mut document = match source {
        Some(source) => source
            .parse::<DocumentMut>()
            .map_err(|error| ConfigError::field("config.toml", error.to_string()))?,
        None => DocumentMut::new(),
    };
    let keymap = current_keymap(&document);
    let root = document.as_table_mut();
    set_value(
        root,
        "schema_version",
        Value::from(i64::from(CONFIG_SCHEMA_VERSION)),
    );
    apply_ui(root, base, draft);
    apply_terminal(root, base, draft);
    apply_agents(root, base, draft);
    apply_files(root, base, draft);
    apply_containers(root, base, draft);
    apply_ports(root, base, draft);
    apply_git(root, base, draft);
    apply_ssh(root, base, draft);
    apply_keymap(root, &keymap, &base.keymap, &draft.keymap);
    apply_profiles(root, base, draft);

    let text = document.to_string();
    let parsed = parse_str(&text, &label).map_err(|error| {
        ConfigError::field(
            "config.toml",
            format!("la escritura produjo un archivo inválido: {error}"),
        )
    })?;
    // Al releer, los perfiles SSH derivan `command` con el `[ssh] binary`
    // del borrador: se compara contra el borrador ya derivado.
    let mut expected = draft.clone();
    expected.derive_ssh_commands();
    if parsed != expected {
        return Err(ConfigError::field(
            "config.toml",
            "la escritura no refleja el borrador; no se aplicó nada",
        ));
    }
    write_atomic(path, text.as_bytes()).map_err(|error| ConfigError::io(path, &error))?;
    Ok(text)
}

fn apply_ui(root: &mut Table, base: &Config, draft: &Config) {
    if base.ui == draft.ui {
        return;
    }
    let Some(table) = ensure_table(root, "ui") else {
        return;
    };
    let ui = &draft.ui;
    set_value(table, "theme", Value::from(ui.theme.as_str()));
    set_optional(table, "font_family", ui.font_family.as_deref());
    set_value(table, "font_size", Value::from(f64::from(ui.font_size)));
    set_value(table, "scale", Value::from(f64::from(ui.scale)));
}

fn apply_terminal(root: &mut Table, base: &Config, draft: &Config) {
    let Some(table) = ensure_table(root, "terminal") else {
        return;
    };
    let terminal = &draft.terminal;
    // El perfil por defecto se escribe siempre que difiera del archivo.
    if table.get("default_profile").and_then(Item::as_str)
        != Some(terminal.default_profile.as_str())
    {
        set_value(
            table,
            "default_profile",
            Value::from(terminal.default_profile.as_str()),
        );
    }
    if base.terminal == draft.terminal {
        return;
    }
    set_optional(table, "font_family", terminal.font_family.as_deref());
    set_value(
        table,
        "font_size",
        Value::from(f64::from(terminal.font_size)),
    );
    set_value(
        table,
        "font_ligatures",
        Value::from(terminal.font_ligatures),
    );
    set_list(table, "font_features", &terminal.font_features);
    set_value(
        table,
        "line_height",
        Value::from(f64::from(terminal.line_height)),
    );
    set_value(
        table,
        "scrollback_lines",
        Value::from(i64::from(terminal.scrollback_lines)),
    );
    set_value(
        table,
        "cursor_style",
        Value::from(terminal.cursor_style.as_str()),
    );
    set_value(table, "cursor_blink", Value::from(terminal.cursor_blink));
    set_value(table, "inline_images", Value::from(terminal.inline_images));
    set_value(table, "link_paths", Value::from(terminal.link_paths));
    set_value(
        table,
        "link_require_ctrl",
        Value::from(terminal.link_require_ctrl),
    );
    set_value(
        table,
        "image_memory_mb",
        Value::from(i64::from(terminal.image_memory_mb)),
    );
}

fn apply_agents(root: &mut Table, base: &Config, draft: &Config) {
    if base.agents == draft.agents {
        return;
    }
    let Some(table) = ensure_table(root, "agents") else {
        return;
    };
    let agents = &draft.agents;
    set_value(table, "enabled", Value::from(agents.enabled));
    set_value(
        table,
        "scan_interval_ms",
        Value::from(i64::try_from(agents.scan_interval_ms).unwrap_or(i64::MAX)),
    );
    set_value(
        table,
        "notify_on_attention",
        Value::from(agents.notify_on_attention),
    );
    set_value(table, "show_quota", Value::from(agents.show_quota));
    set_value(table, "fullscreen_tui", Value::from(agents.fullscreen_tui));
    if base.agents.custom != agents.custom || !table.contains_key("custom") {
        let existing = take_tables_by_id(table, "custom");
        if agents.custom.is_empty() {
            return;
        }
        let tables = rebuild_by_id(existing, &agents.custom, |agent| &agent.id, update_agent);
        table.insert("custom", Item::ArrayOfTables(tables));
    }
}

fn update_agent(table: &mut Table, agent: &CustomAgent) {
    set_value(table, "id", Value::from(agent.id.as_str()));
    set_value(table, "label", Value::from(agent.label.as_str()));
    set_list(table, "binaries", &agent.binaries);
    set_list(table, "script_markers", &agent.script_markers);
    set_optional(table, "icon", agent.icon.as_deref());
    set_optional(table, "command", agent.command.as_deref());
    set_list(table, "resume_args", &agent.resume_args);
}

fn apply_files(root: &mut Table, base: &Config, draft: &Config) {
    if base.files == draft.files {
        return;
    }
    let Some(table) = ensure_table(root, "files") else {
        return;
    };
    let files = &draft.files;
    set_value(table, "show_hidden", Value::from(files.show_hidden));
    set_value(
        table,
        "respect_gitignore",
        Value::from(files.respect_gitignore),
    );
    set_value(table, "builtin_rules", Value::from(files.builtin_rules));
    set_list(table, "exclude", &files.exclude);
    set_optional(table, "editor", files.editor.as_deref());
    if base.files.rules != files.rules || !table.contains_key("rules") {
        let existing = take_tables_by_id(table, "rules");
        if files.rules.is_empty() {
            return;
        }
        let tables = rebuild_by_id(existing, &files.rules, |rule| &rule.id, update_rule);
        table.insert("rules", Item::ArrayOfTables(tables));
    }
}

fn apply_containers(root: &mut Table, base: &Config, draft: &Config) {
    if base.containers == draft.containers {
        return;
    }
    let Some(table) = ensure_table(root, "containers") else {
        return;
    };
    let containers = &draft.containers;
    set_value(table, "enabled", Value::from(containers.enabled));
    set_value(table, "cli", Value::from(containers.cli.as_str()));
    set_value(
        table,
        "refresh_ms",
        Value::from(i64::try_from(containers.refresh_ms).unwrap_or(i64::MAX)),
    );
    set_value(table, "show_stopped", Value::from(containers.show_stopped));
    set_value(
        table,
        "logs_tail",
        Value::from(i64::from(containers.logs_tail)),
    );
}

fn apply_git(root: &mut Table, base: &Config, draft: &Config) {
    if base.git == draft.git {
        return;
    }
    let Some(table) = ensure_table(root, "git") else {
        return;
    };
    let git = &draft.git;
    set_value(table, "enabled", Value::from(git.enabled));
    set_value(table, "binary", Value::from(git.binary.as_str()));
    set_value(table, "pager", Value::from(git.pager.as_str()));
    set_value(
        table,
        "explorer_decorations",
        Value::from(git.explorer_decorations),
    );
    set_value(table, "sidebar_branch", Value::from(git.sidebar_branch));
    set_value(
        table,
        "conventional_commits",
        Value::from(git.conventional_commits),
    );
    set_value(
        table,
        "refresh_ms",
        Value::from(i64::try_from(git.refresh_ms).unwrap_or(i64::MAX)),
    );
}

fn apply_ssh(root: &mut Table, base: &Config, draft: &Config) {
    if base.ssh == draft.ssh {
        return;
    }
    let Some(table) = ensure_table(root, "ssh") else {
        return;
    };
    let ssh = &draft.ssh;
    table.remove("discover");
    set_value(table, "binary", Value::from(ssh.binary.as_str()));
    // Vacía se escribe tal cual: sin la clave volverían los excluidos de
    // fábrica.
    let exclude: Array = ssh.exclude.iter().map(String::as_str).collect();
    set_value(table, "exclude", Value::Array(exclude));
}

fn apply_ports(root: &mut Table, base: &Config, draft: &Config) {
    if base.ports == draft.ports {
        return;
    }
    let Some(table) = ensure_table(root, "ports") else {
        return;
    };
    let ports = &draft.ports;
    set_value(table, "enabled", Value::from(ports.enabled));
    set_value(
        table,
        "refresh_ms",
        Value::from(i64::try_from(ports.refresh_ms).unwrap_or(i64::MAX)),
    );
    set_value(table, "show_system", Value::from(ports.show_system));
}

fn update_rule(table: &mut Table, rule: &FileRule) {
    set_value(table, "id", Value::from(rule.id.as_str()));
    set_value(table, "name", Value::from(rule.name.as_str()));
    set_list(table, "match", &rule.patterns);
    // Las acciones no tienen id: se reconstruyen en orden, reutilizando la
    // tabla de la misma posición para conservar sus comentarios.
    let mut previous: Vec<Table> = match table.remove("actions") {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    previous.truncate(rule.actions.len());
    let mut previous = previous.into_iter();
    let mut actions = ArrayOfTables::new();
    for action in &rule.actions {
        let mut action_table = previous.next().unwrap_or_default();
        update_action(&mut action_table, action);
        actions.push(action_table);
    }
    table.insert("actions", Item::ArrayOfTables(actions));
}

fn update_action(table: &mut Table, action: &FileAction) {
    set_value(table, "label", Value::from(action.label.as_str()));
    set_value(table, "command", Value::from(action.command.as_str()));
    if action.cwd == crate::schema::ActionCwd::Root {
        table.remove("cwd");
    } else {
        set_value(table, "cwd", Value::from(action.cwd.as_str()));
    }
    if action.default {
        set_value(table, "default", Value::from(true));
    } else {
        table.remove("default");
    }
}

fn apply_profiles(root: &mut Table, base: &Config, draft: &Config) {
    let present = matches!(
        root.get("profiles"),
        Some(Item::ArrayOfTables(profiles)) if !profiles.is_empty()
    );
    if base.profiles == draft.profiles && present {
        return;
    }
    let existing = take_tables_by_id(root, "profiles");
    let tables = rebuild_by_id(
        existing,
        &draft.profiles,
        |profile| profile.id.as_str(),
        update_profile,
    );
    root.insert("profiles", Item::ArrayOfTables(tables));
}

fn update_profile(table: &mut Table, profile: &Profile) {
    set_value(table, "id", Value::from(profile.id.as_str()));
    set_value(table, "name", Value::from(profile.name.as_str()));
    set_optional(table, "icon", profile.icon.as_deref());
    match &profile.ssh {
        // En un perfil SSH `command` se deriva al cargar: no se escribe.
        Some(target) => {
            table.remove("command");
            let mut ssh = match table.remove("ssh") {
                Some(Item::Table(ssh)) => ssh,
                _ => Table::new(),
            };
            set_value(&mut ssh, "host", Value::from(target.host.as_str()));
            set_optional(&mut ssh, "user", target.user.as_deref());
            match target.port {
                Some(port) => set_value(&mut ssh, "port", Value::from(i64::from(port))),
                None => {
                    ssh.remove("port");
                }
            }
            set_optional(&mut ssh, "identity", target.identity.as_deref());
            table.insert("ssh", Item::Table(ssh));
        }
        None => {
            table.remove("ssh");
            set_value(table, "command", Value::from(profile.command.as_str()));
        }
    }
}

fn apply_keymap(
    root: &mut Table,
    current: &BTreeMap<String, toml::Value>,
    base: &KeymapConfig,
    draft: &KeymapConfig,
) {
    let before = keymap_entries(base);
    let after = keymap_entries(draft);
    if before == after && *current == after {
        return;
    }
    let Some(table) = ensure_table(root, "keymap") else {
        return;
    };
    // El comentario que precede a la primera clave cuelga de ella: si se
    // borra, se traslada a la nueva primera clave.
    let first_prefix = first_key_prefix(table);
    for key in before.keys().chain(current.keys()) {
        if !after.contains_key(key) {
            table.remove(key);
        }
    }
    for (key, value) in &after {
        if current.get(key) == Some(value) {
            continue;
        }
        if let Some(value) = edit_value(value) {
            set_value(table, key, value);
        }
    }
    if let Some(prefix) = first_prefix {
        restore_first_prefix(table, &prefix);
    }
}

fn first_key_prefix(table: &Table) -> Option<String> {
    let (key, _) = table.iter().next()?;
    table
        .key(key)?
        .leaf_decor()
        .prefix()
        .and_then(|prefix| prefix.as_str())
        .filter(|prefix| !prefix.trim().is_empty())
        .map(str::to_owned)
}

fn restore_first_prefix(table: &mut Table, prefix: &str) {
    let Some(first) = table.iter().next().map(|(key, _)| key.to_owned()) else {
        return;
    };
    let Some(mut key) = table.key_mut(&first) else {
        return;
    };
    let existing = key
        .leaf_decor()
        .prefix()
        .and_then(|prefix| prefix.as_str())
        .unwrap_or_default();
    if existing.trim().is_empty() {
        key.leaf_decor_mut().set_prefix(prefix.to_owned());
    }
}

/// `[keymap]` tal como está ahora en el documento.
fn current_keymap(document: &DocumentMut) -> BTreeMap<String, toml::Value> {
    document
        .to_string()
        .parse::<toml::Table>()
        .ok()
        .and_then(|mut table| match table.remove("keymap") {
            Some(toml::Value::Table(keymap)) => Some(keymap.into_iter().collect()),
            _ => None,
        })
        .unwrap_or_default()
}

/// `[keymap]` como mapa plano `clave -> valor` (incluye `unbind`).
fn keymap_entries(keymap: &KeymapConfig) -> BTreeMap<String, toml::Value> {
    toml::Table::try_from(keymap)
        .map(|table| table.into_iter().collect())
        .unwrap_or_default()
}

fn edit_value(value: &toml::Value) -> Option<Value> {
    Some(match value {
        toml::Value::String(text) => Value::from(text.as_str()),
        toml::Value::Array(items) => {
            let mut array = Array::new();
            for item in items {
                array.push(edit_value(item)?);
            }
            Value::Array(array)
        }
        _ => return None,
    })
}

/// Quita un array de tablas y devuelve sus tablas por `id`.
fn take_tables_by_id(parent: &mut Table, key: &str) -> BTreeMap<String, Table> {
    let mut existing = BTreeMap::new();
    if let Some(Item::ArrayOfTables(tables)) = parent.remove(key) {
        for table in tables.iter() {
            if let Some(id) = table.get("id").and_then(Item::as_str) {
                existing.insert(id.to_owned(), table.clone());
            }
        }
    }
    existing
}

/// Reconstruye un array de tablas en el orden del borrador, reutilizando la
/// tabla previa de cada id para conservar sus comentarios.
fn rebuild_by_id<T>(
    mut existing: BTreeMap<String, Table>,
    items: &[T],
    id: impl Fn(&T) -> &str,
    update: impl Fn(&mut Table, &T),
) -> ArrayOfTables {
    let mut tables = ArrayOfTables::new();
    for item in items {
        let mut table = existing.remove(id(item)).unwrap_or_default();
        update(&mut table, item);
        tables.push(table);
    }
    tables
}

fn set_list(table: &mut Table, key: &str, values: &[String]) {
    if values.is_empty() {
        table.remove(key);
        return;
    }
    let array: Array = values.iter().map(String::as_str).collect();
    set_value(table, key, Value::Array(array));
}

fn set_optional(table: &mut Table, key: &str, value: Option<&str>) {
    match value {
        Some(text) => set_value(table, key, Value::from(text)),
        None => {
            table.remove(key);
        }
    }
}

/// Sustituye un valor conservando el decorado (comentarios y espaciado).
fn set_value(table: &mut Table, key: &str, mut new: Value) {
    if let Some(Item::Value(old)) = table.get_mut(key) {
        *new.decor_mut() = old.decor().clone();
        *old = new;
        return;
    }
    table.insert(key, Item::Value(new));
}

/// Subtabla `key`, creada si falta. Una tabla inline se convierte en tabla.
fn ensure_table<'a>(parent: &'a mut Table, key: &str) -> Option<&'a mut Table> {
    let item = parent
        .entry(key)
        .or_insert_with(|| Item::Table(Table::new()));
    if let Some(inline) = item.as_inline_table() {
        *item = Item::Table(inline.clone().into_table());
    } else if !item.is_table() {
        *item = Item::Table(Table::new());
    }
    item.as_table_mut()
}

#[cfg(test)]
mod tests;
