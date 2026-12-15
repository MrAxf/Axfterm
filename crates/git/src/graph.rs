//! Disposición en carriles del grafo de commits (sin pintar nada).
//!
//! Recorre los commits en orden topológico (el de `git log --topo-order`)
//! con un vector de carriles activos; cada carril espera un commit (el padre
//! de alguno ya visto) y tiene un color estable. Cada fila dice en qué
//! carril va el nodo y qué segmentos dibujar en su mitad superior (de la
//! fila anterior al nodo o rectos) y en la inferior (del nodo a sus padres
//! o rectos). Los huecos que dejan las ramas que terminan se reutilizan.

use crate::log::Commit;

/// Mitad de la fila en la que va un segmento.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Half {
    /// Del borde superior (carril `from`) al centro (carril `to`).
    Top,
    /// Del centro (carril `from`) al borde inferior (carril `to`).
    Bottom,
}

/// Segmento de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Edge {
    pub from: u16,
    pub to: u16,
    pub half: Half,
    /// Índice de color (se cicla en la paleta del tema).
    pub color: u16,
}

/// Carril que sigue por debajo de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lane {
    pub lane: u16,
    pub color: u16,
}

/// Fila del grafo de un commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphRow {
    /// Carril del nodo.
    pub lane: u16,
    /// Color del nodo.
    pub color: u16,
    pub edges: Vec<Edge>,
    /// Carriles activos bajo el commit: las filas intercaladas (archivos
    /// del commit) los pintan como líneas rectas.
    pub below: Vec<Lane>,
    /// Carriles que ocupa la fila (para el ancho de la celda).
    pub width: u16,
}

/// Carril activo: qué commit espera y de qué color es.
#[derive(Clone, Debug)]
struct Active {
    id: String,
    color: u16,
}

/// Coloca los commits en carriles.
pub fn layout(commits: &[Commit]) -> Vec<GraphRow> {
    let mut lanes: Vec<Option<Active>> = Vec::new();
    let mut next_color: u16 = 0;
    let mut new_color = || {
        let color = next_color;
        next_color = next_color.wrapping_add(1);
        color
    };
    let mut rows = Vec::with_capacity(commits.len());
    for commit in commits {
        let width_before = lanes.len();
        // Carril del nodo: el primero que lo espera, o un hueco, o uno nuevo.
        let expected = lanes
            .iter()
            .position(|lane| lane.as_ref().is_some_and(|lane| lane.id == commit.id));
        let (node, color) = match expected {
            Some(index) => (index, lanes[index].as_ref().map_or(0, |lane| lane.color)),
            None => (free_slot(&mut lanes), new_color()),
        };
        let mut edges = Vec::new();
        // Mitad superior: los que esperaban este commit convergen en el
        // nodo; el resto sigue recto.
        for (index, lane) in lanes.iter().enumerate() {
            let Some(lane) = lane else {
                continue;
            };
            let to = if lane.id == commit.id { node } else { index };
            edges.push(Edge {
                from: lane_index(index),
                to: lane_index(to),
                half: Half::Top,
                color: lane.color,
            });
        }
        for lane in &mut lanes {
            if lane.as_ref().is_some_and(|lane| lane.id == commit.id) {
                *lane = None;
            }
        }
        // Mitad inferior: el primer padre hereda el carril y el color; los
        // demás van al carril que ya los espera o a uno nuevo.
        let mut created: Vec<usize> = Vec::new();
        for (order, parent) in commit.parents.iter().enumerate() {
            let waiting = lanes
                .iter()
                .position(|lane| lane.as_ref().is_some_and(|lane| &lane.id == parent));
            match waiting {
                // El primer padre ya lo espera un carril a la derecha: ese
                // carril se dobla hacia el del nodo, que sigue recto (la
                // rama principal no se desplaza).
                Some(index) if order == 0 && index > node && lanes[node].is_none() => {
                    let moved = lanes[index].take();
                    let moved_color = moved.as_ref().map_or(color, |lane| lane.color);
                    edges.push(Edge {
                        from: lane_index(index),
                        to: lane_index(node),
                        half: Half::Bottom,
                        color: moved_color,
                    });
                    lanes[node] = Some(Active {
                        id: parent.clone(),
                        color,
                    });
                    created.push(node);
                    edges.push(bottom(node, node, color));
                }
                Some(index) => {
                    let target_color = lanes[index].as_ref().map_or(color, |lane| lane.color);
                    edges.push(bottom(
                        node,
                        index,
                        if order == 0 { color } else { target_color },
                    ));
                }
                None => {
                    let (slot, lane_color) = if order == 0 && lanes[node].is_none() {
                        (node, color)
                    } else {
                        (free_slot(&mut lanes), new_color())
                    };
                    lanes[slot] = Some(Active {
                        id: parent.clone(),
                        color: lane_color,
                    });
                    created.push(slot);
                    edges.push(bottom(node, slot, lane_color));
                }
            }
        }
        // Los carriles que ya estaban siguen rectos.
        let mut below = Vec::new();
        for (index, lane) in lanes.iter().enumerate() {
            let Some(lane) = lane else {
                continue;
            };
            below.push(Lane {
                lane: lane_index(index),
                color: lane.color,
            });
            if !created.contains(&index) {
                edges.push(bottom(index, index, lane.color));
            }
        }
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        let width = width_before.max(lanes.len()).max(node + 1);
        rows.push(GraphRow {
            lane: lane_index(node),
            color,
            edges,
            below,
            width: lane_index(width),
        });
    }
    rows
}

/// Segmento de la mitad inferior.
fn bottom(from: usize, to: usize, color: u16) -> Edge {
    Edge {
        from: lane_index(from),
        to: lane_index(to),
        half: Half::Bottom,
        color,
    }
}

/// Primer hueco libre (o uno nuevo al final).
fn free_slot(lanes: &mut Vec<Option<Active>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(index) => index,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

fn lane_index(index: usize) -> u16 {
    u16::try_from(index).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.into(),
            parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
            author: String::new(),
            time: 0,
            refs: Vec::new(),
            subject: String::new(),
        }
    }

    fn bottoms(row: &GraphRow) -> Vec<(u16, u16)> {
        let mut edges: Vec<(u16, u16)> = row
            .edges
            .iter()
            .filter(|edge| edge.half == Half::Bottom)
            .map(|edge| (edge.from, edge.to))
            .collect();
        edges.sort_unstable();
        edges
    }

    fn tops(row: &GraphRow) -> Vec<(u16, u16)> {
        let mut edges: Vec<(u16, u16)> = row
            .edges
            .iter()
            .filter(|edge| edge.half == Half::Top)
            .map(|edge| (edge.from, edge.to))
            .collect();
        edges.sort_unstable();
        edges
    }

    #[test]
    fn linear_history_stays_in_one_lane() {
        let rows = layout(&[commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])]);
        assert!(rows.iter().all(|row| row.lane == 0 && row.width == 1));
        assert!(tops(&rows[0]).is_empty());
        assert_eq!(bottoms(&rows[0]), [(0, 0)]);
        assert_eq!(tops(&rows[1]), [(0, 0)]);
        // La raíz no sigue hacia abajo.
        assert!(bottoms(&rows[2]).is_empty());
        assert!(rows[2].below.is_empty());
        let colors: Vec<u16> = rows.iter().map(|row| row.color).collect();
        assert_eq!(colors, [0, 0, 0]);
    }

    #[test]
    fn branch_and_merge() {
        // m fusiona f (rama) en b; f y b salen de a.
        let rows = layout(&[
            commit("m", &["b", "f"]),
            commit("f", &["a"]),
            commit("b", &["a"]),
            commit("a", &[]),
        ]);
        assert_eq!(rows[0].lane, 0);
        assert_eq!(bottoms(&rows[0]), [(0, 0), (0, 1)]);
        assert_eq!(rows[0].width, 2);
        // f en el carril 1, con otro color; b sigue en el 0.
        assert_eq!(rows[1].lane, 1);
        assert_ne!(rows[1].color, rows[0].color);
        assert_eq!(tops(&rows[1]), [(0, 0), (1, 1)]);
        // f espera a «a» en su carril; b también: el carril de f se dobla
        // hacia el de b, que sigue recto hasta «a».
        assert_eq!(rows[2].lane, 0);
        assert_eq!(bottoms(&rows[2]), [(0, 0), (1, 0)]);
        assert_eq!(rows[3].lane, 0);
        assert_eq!(tops(&rows[3]), [(0, 0)]);
        assert!(rows[3].below.is_empty());
    }

    #[test]
    fn two_branch_tips_converge() {
        // Dos puntas (x, y) con el mismo padre.
        let rows = layout(&[commit("x", &["p"]), commit("y", &["p"]), commit("p", &[])]);
        assert_eq!(rows[0].lane, 0);
        assert_eq!(rows[1].lane, 1);
        // y no tenía carril: no hay segmento superior hacia su nodo.
        assert_eq!(tops(&rows[1]), [(0, 0)]);
        // y busca a p, que ya espera el carril 0: diagonal hacia él.
        assert_eq!(bottoms(&rows[1]), [(0, 0), (1, 0)]);
        assert_eq!(rows[2].lane, 0);
        assert_eq!(tops(&rows[2]), [(0, 0)]);
    }

    #[test]
    fn freed_lanes_are_reused() {
        let rows = layout(&[
            commit("m", &["b", "f"]),
            commit("f", &["a"]),
            commit("b", &["a"]),
            commit("a", &["z"]),
            commit("t", &["z"]),
            commit("z", &[]),
        ]);
        // Tras la convergencia en «a», el carril 1 queda libre y «t» lo usa.
        assert_eq!(rows[4].lane, 1);
        assert_eq!(rows[4].width, 2);
    }

    #[test]
    fn parents_outside_the_page_keep_their_lanes_open() {
        let rows = layout(&[commit("b", &["a"]), commit("x", &["y"])]);
        assert_eq!(rows[1].lane, 1);
        assert_eq!(rows[1].below.len(), 2);
        assert_eq!(bottoms(&rows[1]), [(0, 0), (1, 1)]);
    }

    #[test]
    fn lane_colors_are_stable_down_the_lane() {
        let rows = layout(&[
            commit("m", &["b", "f"]),
            commit("f", &["e"]),
            commit("b", &["a"]),
            commit("e", &["a"]),
            commit("a", &[]),
        ]);
        let branch = rows[1].color;
        assert_eq!(rows[3].color, branch);
        assert_eq!(rows[3].lane, 1);
        assert_eq!(rows[2].color, rows[0].color);
    }
}
