//! `git diff --numstat -z`: líneas añadidas y quitadas por archivo.
//!
//! Con `-z` cada entrada es `<añadidas>\t<quitadas>\t<ruta>\0`; un renombrado
//! deja la ruta vacía y la sigue con `<origen>\0<destino>\0`. Los binarios
//! llevan `-` en lugar de números.

use std::collections::BTreeMap;

/// Líneas de un archivo; `None` si es binario.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LineStat {
    /// Líneas añadidas.
    pub added: u32,
    /// Líneas quitadas.
    pub removed: u32,
}

impl LineStat {
    /// Suma.
    pub fn plus(self, other: Self) -> Self {
        Self {
            added: self.added.saturating_add(other.added),
            removed: self.removed.saturating_add(other.removed),
        }
    }
}

/// Estadística por ruta (la de destino en los renombrados). Un binario se
/// guarda como `None`.
pub type NumStat = BTreeMap<String, Option<LineStat>>;

/// Parsea la salida de `diff --numstat -z`.
pub fn parse(output: &str) -> NumStat {
    let mut stats = NumStat::new();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        let mut fields = record.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let path = if path.is_empty() {
            // Renombrado: origen y destino en los dos registros siguientes.
            let _from = records.next();
            match records.next() {
                Some(to) if !to.is_empty() => to,
                _ => continue,
            }
        } else {
            path
        };
        let stat = match (added.parse(), removed.parse()) {
            (Ok(added), Ok(removed)) => Some(LineStat { added, removed }),
            _ => None,
        };
        stats.insert(path.to_owned(), stat);
    }
    stats
}

/// Lee las líneas cambiadas del índice (`staged`) o del árbol de trabajo.
pub fn read(
    repo: &crate::Repo,
    staged: bool,
    timeout: std::time::Duration,
) -> Result<NumStat, crate::GitError> {
    let mut args = vec!["diff", "--numstat", "-z", "-M"];
    if staged {
        args.push("--cached");
    }
    let bytes = crate::cli::run(repo, &args, timeout)?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

/// Total de varias estadísticas (los binarios no suman líneas).
pub fn total<'a>(stats: impl IntoIterator<Item = &'a Option<LineStat>>) -> LineStat {
    stats
        .into_iter()
        .flatten()
        .fold(LineStat::default(), |sum, stat| sum.plus(*stat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_binary_and_renamed() {
        let output = concat!(
            "12\t3\tcrates/app/src/main.rs\0",
            "-\t-\tassets/icon.png\0",
            "0\t0\t\0src/url.rs\0src/links/url.rs\0",
            "5\t0\tcon espacios ñ.txt\0",
        );
        let stats = parse(output);
        assert_eq!(
            stats.get("crates/app/src/main.rs"),
            Some(&Some(LineStat {
                added: 12,
                removed: 3
            }))
        );
        assert_eq!(stats.get("assets/icon.png"), Some(&None));
        assert!(stats.contains_key("src/links/url.rs"));
        assert!(!stats.contains_key("src/url.rs"));
        assert!(stats.contains_key("con espacios ñ.txt"));
        assert_eq!(
            total(stats.values()),
            LineStat {
                added: 17,
                removed: 3
            }
        );
    }

    #[test]
    fn empty_output_is_empty() {
        assert!(parse("").is_empty());
        assert!(parse("garbage").is_empty());
    }
}
