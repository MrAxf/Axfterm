//! A qué pestaña pertenece un proceso: se sube por sus padres hasta dar con
//! la shell de alguna pestaña.

use std::collections::{HashMap, HashSet};

/// Saltos máximos hacia arriba (protección ante árboles patológicos).
const MAX_DEPTH: usize = 64;

/// Clave de la shell de la que desciende `pid` (o `pid` mismo si es una
/// shell). `parents` es `pid → padre`; `shells`, `pid de shell → clave`.
pub fn resolve<K: Copy>(
    pid: u32,
    parents: &HashMap<u32, u32>,
    shells: &HashMap<u32, K>,
) -> Option<K> {
    let mut seen = HashSet::new();
    let mut current = pid;
    for _ in 0..MAX_DEPTH {
        if let Some(key) = shells.get(&current) {
            return Some(*key);
        }
        if !seen.insert(current) {
            return None;
        }
        current = *parents.get(&current)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_up_to_the_shell() {
        let parents = HashMap::from([(30, 20), (20, 10), (10, 1)]);
        let shells = HashMap::from([(10, 'a')]);
        assert_eq!(resolve(30, &parents, &shells), Some('a'));
        assert_eq!(resolve(10, &parents, &shells), Some('a'));
        assert_eq!(resolve(1, &parents, &shells), None);
        assert_eq!(resolve(99, &parents, &shells), None);
    }

    #[test]
    fn survives_cycles() {
        let parents = HashMap::from([(1, 2), (2, 1)]);
        let shells: HashMap<u32, char> = HashMap::new();
        assert_eq!(resolve(1, &parents, &shells), None);
    }
}
