//! Where a component sits in the world, and which one is active, from `component.list`.
//!
//! In a component that is placed anywhere but at the design's origin, SolidCraft 0.54.1 takes a
//! plugin's positions (a box's corner) as world points and its picks (a fillet's edge) as points
//! of the component, and a feature so made then fails to find its pick again
//! (docs/development.md). So a case is made in the design itself, and a case whose component the
//! person moved or turned is built again with its placement put at the design's origin for the
//! build, as a move not yet captured, and given back afterwards (`component.revert_position`).

use serde_json::{json, Value};

/// A rigid placement: a turn and then a move, column-major as `component.list` gives an
/// occurrence's `transform` (`m[column][row]`, the move in the last column).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement(pub [[f64; 4]; 4]);

impl Default for Placement {
    fn default() -> Self {
        Placement::IDENTITY
    }
}

impl Placement {
    pub const IDENTITY: Placement = Placement([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    /// An occurrence's transform as `component.list` gives it; left out (the compact list leaves
    /// out identity transforms) or unreadable: none.
    pub fn of(transform: &Value) -> Placement {
        let read = || -> Option<[[f64; 4]; 4]> {
            let columns = transform.as_array()?;
            let mut m = [[0.0; 4]; 4];
            for (c, column) in columns.iter().enumerate().take(4) {
                for (r, v) in column.as_array()?.iter().enumerate().take(4) {
                    m[c][r] = v.as_f64()?;
                }
            }
            (columns.len() == 4).then_some(m)
        };
        read().map_or(Placement::IDENTITY, Placement)
    }

    /// This placement after `inner`: a point of the inner frame carried through both.
    pub fn then_inner(&self, inner: &Placement) -> Placement {
        let (a, b) = (self.0, inner.0);
        let mut m = [[0.0; 4]; 4];
        for (c, column) in m.iter_mut().enumerate() {
            for (r, v) in column.iter_mut().enumerate() {
                *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
            }
        }
        Placement(m)
    }

    pub fn is_identity(&self) -> bool {
        (0..4).all(|c| (0..4).all(|r| (self.0[c][r] - Placement::IDENTITY.0[c][r]).abs() < 1e-9))
    }

    /// The placement that undoes this one (a rigid one: a turn and a move).
    pub fn inverse(&self) -> Placement {
        let m = self.0;
        let mut r = Placement::IDENTITY.0;
        for c in 0..3 {
            for row in 0..3 {
                r[c][row] = m[row][c];
            }
        }
        for row in 0..3 {
            r[3][row] = -(0..3).map(|k| m[row][k] * m[3][k]).sum::<f64>();
        }
        Placement(r)
    }

    /// The placement as `occurrence.move`'s `to_matrix` takes it: three rows, the move last in
    /// each.
    pub fn rows(&self) -> Vec<f64> {
        let m = self.0;
        (0..3).flat_map(|row| (0..4).map(move |c| m[c][row])).collect()
    }

    /// The world point of a point of this frame.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = self.0;
        std::array::from_fn(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r])
    }
}

/// What `component.list` says of the design's components: where each sits and which one is
/// active.
pub struct Design<'a> {
    pub list: &'a Value,
}

impl Design<'_> {
    fn component(&self, id: u64) -> Option<&Value> {
        self.list["components"].as_array()?.iter().find(|c| c["id"].as_u64() == Some(id))
    }

    /// The design itself: the component without a parent (0 in every design seen).
    pub fn root(&self) -> u64 {
        self.list["components"].as_array().into_iter().flatten().find(|c| c["parent"].is_null()).and_then(|c| c["id"].as_u64()).unwrap_or(0)
    }

    /// Where a component's first placement sits in the world: its transform after its parent's,
    /// up to the design.
    pub fn placement(&self, id: u64) -> Placement {
        let mut at = Placement::IDENTITY;
        let mut id = id;
        // a design is at most 64 placements deep
        for _ in 0..64 {
            let Some(component) = self.component(id) else { break };
            let Some(parent) = component["parent"].as_u64() else { break };
            let transform = &component["occurrences"][0]["transform"];
            at = Placement::of(transform).then_inner(&at);
            id = parent;
        }
        at
    }

    /// The parameters of `component.activate` that make the component active again that was
    /// active when the list was made, in the placement it was active in.
    pub fn reactivate(&self) -> Value {
        let active = self.list["active"].as_u64().unwrap_or_else(|| self.root());
        let path: Vec<u64> = self.list["active_path"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        match path.last() {
            Some(occurrence) if active != self.root() => json!({"component": active, "occurrence": occurrence, "path": path}),
            _ => json!({"component": active}),
        }
    }

    /// A component's first placement, as `component.list` gives it.
    pub fn occurrence(&self, id: u64) -> Option<&Value> {
        self.component(id)?["occurrences"].as_array()?.first()
    }

    /// The occurrences from the design down to a component's first placement: the `path` of
    /// `occurrence.move`.
    pub fn path(&self, id: u64) -> Vec<u64> {
        let mut path = Vec::new();
        let mut id = id;
        for _ in 0..64 {
            let Some(occurrence) = self.occurrence(id).and_then(|o| o["id"].as_u64()) else { break };
            path.insert(0, occurrence);
            match self.parent(id) {
                Some(parent) if parent != self.root() => id = parent,
                _ => break,
            }
        }
        path
    }

    /// Whether a placement has a move the person has not captured yet.
    pub fn pending(&self, occurrence: u64) -> bool {
        self.list["pending_moves"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o.as_u64() == Some(occurrence) || o["occurrence"].as_u64() == Some(occurrence))
    }

    /// The component a component is placed in (none for the design itself).
    pub fn parent(&self, id: u64) -> Option<u64> {
        self.component(id)?["parent"].as_u64()
    }

    /// Whether the design itself is the active component.
    pub fn root_active(&self) -> bool {
        self.list["active"].as_u64().is_none_or(|a| a == self.root())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x: f64, y: f64, z: f64) -> Value {
        json!([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, y, z, 1.0]])
    }

    #[test]
    fn a_moved_and_turned_placement_carries_points() {
        // a quarter turn about Z, then moved by 30, 20, 5
        let at = Placement::of(&json!([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [30.0, 20.0, 5.0, 1.0]]));
        assert_eq!(at.apply([1.0, 2.0, 3.0]), [28.0, 21.0, 8.0]);
        let back = at.inverse();
        let p = back.apply([28.0, 21.0, 8.0]);
        assert!((p[0] - 1.0).abs() < 1e-12 && (p[1] - 2.0).abs() < 1e-12 && (p[2] - 3.0).abs() < 1e-12);
        assert!(at.then_inner(&back).is_identity());
        assert_eq!(at.rows(), vec![0.0, -1.0, 0.0, 30.0, 1.0, 0.0, 0.0, 20.0, 0.0, 0.0, 1.0, 5.0]);
        assert!(!at.is_identity());
        assert!(Placement::of(&Value::Null).is_identity());
    }

    #[test]
    fn a_nested_component_sits_where_its_parents_put_it() {
        let list = json!({
            "active": 3, "active_path": [2, 4],
            "components": [
                {"id": 0, "parent": null, "occurrences": []},
                {"id": 1, "parent": 0, "occurrences": [{"id": 2, "parent": 0, "transform": moved(30.0, 20.0, 5.0)}]},
                {"id": 3, "parent": 1, "occurrences": [{"id": 4, "parent": 1, "transform": moved(1.0, 2.0, 3.0)}]},
                {"id": 5, "parent": 0, "occurrences": [{"id": 6, "parent": 0}]}
            ]
        });
        let design = Design { list: &list };
        assert_eq!(design.placement(3).apply([0.0, 0.0, 0.0]), [31.0, 22.0, 8.0]);
        assert!(design.placement(5).is_identity());
        assert!(design.placement(0).is_identity());
        assert_eq!(design.path(3), vec![2, 4]);
        assert_eq!(design.path(5), vec![6]);
        assert_eq!(design.root(), 0);
        assert!(!design.root_active());
        assert_eq!(design.reactivate(), json!({"component": 3, "occurrence": 4, "path": [2, 4]}));
        let list = json!({"active": 0, "components": [{"id": 0, "parent": null}]});
        assert!(Design { list: &list }.root_active());
    }
}
