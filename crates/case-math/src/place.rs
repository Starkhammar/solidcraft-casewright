//! Where a new case stands among the cases already in the design.

/// A case's outline on the ground: its outside, in world millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// The room left between two cases when one has to move aside.
pub const BETWEEN: f64 = 10.0;

impl Footprint {
    /// True when the two stand closer than `between` (touching counts as apart by 0).
    fn crowds(&self, other: &Footprint, between: f64) -> bool {
        // a hundredth of slack, so that a case placed exactly `between` away is free
        let room = between - 0.005;
        self.x0 < other.x1 + room && other.x0 < self.x1 + room && self.y0 < other.y1 + room && other.y0 < self.y1 + room
    }

    /// True when the two overlap (share more than an edge).
    fn overlaps(&self, other: &Footprint) -> bool {
        self.crowds(other, 0.0)
    }
}

/// The place for a new case: the one asked for when it overlaps no case there is; otherwise
/// moved along X to the first place that leaves [`BETWEEN`] to every case, with the case whose
/// place it was (the first it overlapped).
pub fn free_place(wanted: Footprint, taken: &[(String, Footprint)]) -> (Footprint, Option<String>) {
    let Some((owner, _)) = taken.iter().find(|(_, there)| wanted.overlaps(there)) else {
        return (wanted, None);
    };
    let length = wanted.x1 - wanted.x0;
    let mut place = wanted;
    // each move goes past a case that is in the way, so it ends after at most one move a case
    for _ in 0..=taken.len() {
        let Some((_, blocker)) = taken.iter().find(|(_, there)| place.crowds(there, BETWEEN)) else { break };
        place.x0 = crate::rounded(blocker.x1 + BETWEEN);
        place.x1 = place.x0 + length;
    }
    (place, Some(owner.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x0: f64, y0: f64) -> Footprint {
        Footprint { x0, y0, x1: x0 + 91.0, y1: y0 + 62.0 }
    }

    fn named(cases: &[(&str, Footprint)]) -> Vec<(String, Footprint)> {
        cases.iter().map(|(id, place)| (id.to_string(), *place)).collect()
    }

    #[test]
    fn a_free_place_is_kept() {
        assert_eq!(free_place(at(0.0, 0.0), &[]), (at(0.0, 0.0), None));
        // beside another case, touching or close: the person chose it, and it does not overlap
        let taken = named(&[("c1", at(0.0, 0.0))]);
        assert_eq!(free_place(at(91.0, 0.0), &taken), (at(91.0, 0.0), None));
        assert_eq!(free_place(at(0.0, 65.0), &taken), (at(0.0, 65.0), None));
    }

    #[test]
    fn a_taken_place_moves_the_case_along_x_with_10_mm_between() {
        let taken = named(&[("c1", at(0.0, 0.0))]);
        assert_eq!(free_place(at(0.0, 0.0), &taken), (at(101.0, 0.0), Some("c1".into())));
        assert_eq!(free_place(at(50.0, 30.0), &taken), (at(101.0, 30.0), Some("c1".into())));
    }

    #[test]
    fn the_first_free_place_may_be_past_several_cases() {
        let taken = named(&[("c1", at(0.0, 0.0)), ("c2", at(101.0, 0.0)), ("c3", at(202.0, 40.0))]);
        assert_eq!(free_place(at(0.0, 0.0), &taken), (at(303.0, 0.0), Some("c1".into())));
        // a case far off in Y is not in the way
        let taken = named(&[("c1", at(0.0, 0.0)), ("c2", at(101.0, 200.0))]);
        assert_eq!(free_place(at(0.0, 0.0), &taken), (at(101.0, 0.0), Some("c1".into())));
    }

    #[test]
    fn cases_in_any_order_are_passed() {
        let taken = named(&[("c2", at(101.0, 0.0)), ("c1", at(0.0, 0.0))]);
        let (place, owner) = free_place(at(10.0, 0.0), &taken);
        assert_eq!((place, owner.as_deref()), (at(202.0, 0.0), Some("c1")));
    }
}
