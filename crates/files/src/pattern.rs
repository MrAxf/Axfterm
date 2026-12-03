//! Patrones de nombre con `*` y `?`, sin distinguir mayúsculas.
//!
//! Un patrón sin `/` se compara con el nombre del archivo; con `/`, con la
//! ruta relativa al proyecto (separada por `/`). Es deliberadamente más
//! pequeño que un glob completo: basta para reglas y exclusiones y no hay
//! sintaxis que pueda fallar al compilar.

/// Patrón compilado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    chars: Vec<char>,
    on_path: bool,
}

impl Pattern {
    /// Compila un patrón. Las barras invertidas se tratan como `/`.
    pub fn new(pattern: &str) -> Self {
        let normalized = pattern.trim().replace('\\', "/");
        let normalized = normalized.trim_start_matches("./");
        let on_path = normalized.contains('/');
        Self {
            chars: normalized
                .trim_start_matches('/')
                .to_lowercase()
                .chars()
                .collect(),
            on_path,
        }
    }

    /// ¿Coincide con el archivo `name`, cuya ruta relativa es `rel`?
    pub fn matches(&self, name: &str, rel: &str) -> bool {
        let subject = if self.on_path { rel } else { name };
        let subject: Vec<char> = subject.to_lowercase().chars().collect();
        wildcard(&self.chars, &subject)
    }
}

/// Conjunto de patrones: coincide si coincide alguno.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatternSet(Vec<Pattern>);

impl PatternSet {
    /// Compila una lista de patrones; ignora los vacíos.
    pub fn new<S: AsRef<str>>(patterns: &[S]) -> Self {
        Self(
            patterns
                .iter()
                .map(AsRef::as_ref)
                .filter(|pattern| !pattern.trim().is_empty())
                .map(Pattern::new)
                .collect(),
        )
    }

    /// ¿Coincide algún patrón?
    pub fn matches(&self, name: &str, rel: &str) -> bool {
        self.0.iter().any(|pattern| pattern.matches(name, rel))
    }

    /// ¿No hay patrones?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Comparación clásica con retroceso al último `*` (lineal en la práctica).
fn wildcard(pattern: &[char], subject: &[char]) -> bool {
    let (mut p, mut s) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while s < subject.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, s));
                p += 1;
            }
            Some(&c) if c == '?' || c == subject[s] => {
                p += 1;
                s += 1;
            }
            _ => match star {
                Some((star_p, star_s)) => {
                    p = star_p + 1;
                    s = star_s + 1;
                    star = Some((star_p, star_s + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_case_insensitively() {
        let pattern = Pattern::new("docker-compose*.yml");
        assert!(pattern.matches("docker-compose.yml", "docker-compose.yml"));
        assert!(pattern.matches("Docker-Compose.prod.YML", "x/Docker-Compose.prod.YML"));
        assert!(!pattern.matches("docker-compose.yaml", "docker-compose.yaml"));
        assert!(!pattern.matches("my-docker-compose.yml", "my-docker-compose.yml"));
    }

    #[test]
    fn question_mark_and_exact_names() {
        assert!(Pattern::new("Makefile").matches("makefile", "makefile"));
        assert!(Pattern::new("?.txt").matches("a.txt", "a.txt"));
        assert!(!Pattern::new("?.txt").matches("ab.txt", "ab.txt"));
        assert!(Pattern::new("*").matches("cualquiera", "cualquiera"));
    }

    #[test]
    fn patterns_with_slash_match_the_relative_path() {
        let pattern = Pattern::new("deploy/*.yml");
        assert!(pattern.matches("app.yml", "deploy/app.yml"));
        assert!(!pattern.matches("app.yml", "app.yml"));
        assert!(Pattern::new(r".\deploy\app.yml").matches("app.yml", "deploy/app.yml"));
    }

    #[test]
    fn set_matches_any_and_skips_empty() {
        let set = PatternSet::new(&["*.log", "", "node_modules"]);
        assert!(set.matches("debug.log", "debug.log"));
        assert!(set.matches("node_modules", "web/node_modules"));
        assert!(!set.matches("main.rs", "src/main.rs"));
        assert!(PatternSet::new::<&str>(&[]).is_empty());
    }
}
