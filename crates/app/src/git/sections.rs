//! Secciones apiladas del panel Git («Cambios», «Grafo»): qué fracción del
//! alto ocupa cada una y cómo la cambia el divisor arrastrable.
//!
//! Puro: los pesos (por mil) se guardan en la sesión por id; aquí se
//! convierten en fracciones de las secciones abiertas y se recalculan al
//! arrastrar. Las plegadas solo ocupan su cabecera y no cuentan.

use std::collections::{BTreeMap, BTreeSet};

/// Sección del panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Changes,
    Graph,
}

/// Secciones de arriba abajo.
pub(crate) const SECTIONS: [Section; 2] = [Section::Changes, Section::Graph];

/// Fracción mínima de una sección abierta.
pub(crate) const MIN_FRACTION: f32 = 0.12;

/// Peso total de referencia (los pesos van por mil).
const SCALE: f32 = 1000.0;

impl Section {
    /// Id estable (sesión).
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Graph => "graph",
        }
    }

    /// Título de la cabecera.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Changes => "Cambios",
            Self::Graph => "Grafo",
        }
    }

    /// Peso por mil si la sesión no dice otro.
    fn default_weight(self) -> u16 {
        match self {
            Self::Changes => 560,
            Self::Graph => 440,
        }
    }
}

/// Peso de `section` en `weights` (o el predeterminado; nunca 0).
fn weight(weights: &BTreeMap<String, u16>, section: Section) -> f32 {
    f32::from(
        weights
            .get(section.id())
            .copied()
            .unwrap_or_else(|| section.default_weight())
            .max(1),
    )
}

/// Secciones abiertas, en orden.
pub(crate) fn open_sections(collapsed: &BTreeSet<String>) -> Vec<Section> {
    SECTIONS
        .into_iter()
        .filter(|section| !collapsed.contains(section.id()))
        .collect()
}

/// Fracción del alto disponible de cada sección abierta (suman 1).
pub(crate) fn fractions(weights: &BTreeMap<String, u16>, open: &[Section]) -> Vec<f32> {
    let total: f32 = open.iter().map(|section| weight(weights, *section)).sum();
    if total <= 0.0 {
        return Vec::new();
    }
    open.iter()
        .map(|section| weight(weights, *section) / total)
        .collect()
}

/// Nuevas fracciones al soltar el divisor que hay tras la sección abierta
/// `divider` en `boundary` (0–1 del alto disponible). Solo cambian las dos
/// vecinas; ninguna baja de [`MIN_FRACTION`].
pub(crate) fn drag(fractions: &[f32], divider: usize, boundary: f32) -> Vec<f32> {
    let mut next = fractions.to_vec();
    if divider + 1 >= next.len() {
        return next;
    }
    let start: f32 = next[..divider].iter().sum();
    let pair = next[divider] + next[divider + 1];
    let min = MIN_FRACTION.min(pair / 2.0);
    let first = (boundary - start).clamp(min, pair - min);
    next[divider] = first;
    next[divider + 1] = pair - first;
    next
}

/// Pesos por mil de las secciones abiertas con `fractions`; las plegadas
/// conservan el suyo.
pub(crate) fn to_weights(
    previous: &BTreeMap<String, u16>,
    open: &[Section],
    fractions: &[f32],
) -> BTreeMap<String, u16> {
    let mut weights = previous.clone();
    let open_total: f32 = open.iter().map(|section| weight(previous, *section)).sum();
    for (section, fraction) in open.iter().zip(fractions) {
        // Se conserva la escala de lo abierto para no alterar las plegadas.
        let value = (fraction * open_total.max(SCALE / 10.0)).round();
        weights.insert(
            section.id().to_owned(),
            value.clamp(1.0, f32::from(u16::MAX)) as u16,
        );
    }
    weights
}

/// Pesos con el reparto predeterminado de las abiertas (doble clic).
pub(crate) fn reset_weights(
    previous: &BTreeMap<String, u16>,
    open: &[Section],
) -> BTreeMap<String, u16> {
    let mut weights = previous.clone();
    for section in open {
        weights.remove(section.id());
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn default_split_and_collapsed_sections() {
        let weights = BTreeMap::new();
        let open = open_sections(&BTreeSet::new());
        assert_eq!(open, SECTIONS);
        let split = fractions(&weights, &open);
        assert!(close(split[0], 0.56) && close(split[1], 0.44));
        // Con el grafo plegado, Cambios se queda todo el alto.
        let collapsed: BTreeSet<String> = ["graph".to_owned()].into();
        let open = open_sections(&collapsed);
        assert_eq!(open, [Section::Changes]);
        assert_eq!(fractions(&weights, &open), [1.0]);
    }

    #[test]
    fn drag_moves_only_the_neighbours_and_respects_minimums() {
        let split = drag(&[0.6, 0.4], 0, 0.3);
        assert!(close(split[0], 0.3) && close(split[1], 0.7));
        let split = drag(&[0.6, 0.4], 0, 0.99);
        assert!(close(split[1], MIN_FRACTION));
        let split = drag(&[0.6, 0.4], 0, -1.0);
        assert!(close(split[0], MIN_FRACTION));
        // Sin vecina inferior no cambia nada.
        assert_eq!(drag(&[1.0], 0, 0.5), [1.0]);
    }

    #[test]
    fn weights_round_trip_through_fractions() {
        let open = SECTIONS.to_vec();
        let weights = to_weights(&BTreeMap::new(), &open, &[0.25, 0.75]);
        let split = fractions(&weights, &open);
        assert!(close(split[0], 0.25) && close(split[1], 0.75));
        assert!(reset_weights(&weights, &open).is_empty());
    }
}
