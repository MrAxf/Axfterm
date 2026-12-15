//! Citado para un shell POSIX remoto (`ssh`), sin depender del shell local.

/// Cita `text` entre comillas simples: `it's` → `'it'\''s'`.
pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Cita una ruta remota para `cd`. `~` se deja fuera de las comillas para
/// que el shell remoto lo expanda.
pub(crate) fn cd_arg(dir: &str) -> String {
    match dir.strip_prefix('~') {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~/{}", quote(&rest[1..])),
        _ => quote(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_survive_single_quotes_and_keep_the_tilde_outside() {
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(cd_arg("~"), "~");
        assert_eq!(cd_arg("~/my app"), "~/'my app'");
        assert_eq!(cd_arg("/srv/x"), "'/srv/x'");
        assert_eq!(cd_arg("~app"), "'~app'");
    }
}
