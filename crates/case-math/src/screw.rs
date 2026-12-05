//! The board screws offered and the sizes that go with each.

/// The screw that goes up through the floor, the standoff and the board's mounting hole into
/// the cover's column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screw {
    M2,
    M2_5,
    M3,
}

/// The sizes of one screw, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrewSizes {
    /// The hole through floor and standoff that the screw passes freely.
    pub clearance: f64,
    /// The hole in the cover's column that the screw cuts its own thread in.
    pub pilot: f64,
    /// The widest diameter of the 90 degree countersink under the floor.
    pub countersink: f64,
    /// The standoff under the board: the clearance hole with 1.55 mm of wall round it.
    pub standoff: f64,
    /// The column in the cover: the pilot hole with 1.7 mm of wall round it.
    pub column: f64,
}

/// The countersink takes the largest countersunk head of the screw and 0.2 mm more: the head's
/// largest diameter is the theoretical maximum of ISO 7046-1 (cross recessed countersunk head;
/// M2 4.4, M2.5 5.5, M3 6.3) or of ISO 10642 (hexagon socket countersunk head, from M3: 6.72),
/// whichever is larger. These maxima are the values the project's review quoted from the two
/// standards; the standards themselves were not at hand to check them against.
///
/// TO BE CHECKED AGAINST A STANDARD BEFORE RELEASE: the clearance and pilot diameters are from
/// memory (the trial case used the M2.5 row), not from ISO 273 (clearance holes) or a maker's
/// table for self-tapping pilot holes in printed plastic. The standoff and column diameters are
/// this project's own (the trial's 6.0 and 5.5 for M2.5, the others with the same wall round
/// the hole).
const SIZES: [(Screw, &str, ScrewSizes); 3] = [
    (Screw::M2, "M2", ScrewSizes { clearance: 2.4, pilot: 1.7, countersink: 4.6, standoff: 5.5, column: 5.1 }),
    (Screw::M2_5, "M2.5", ScrewSizes { clearance: 2.9, pilot: 2.1, countersink: 5.7, standoff: 6.0, column: 5.5 }),
    (Screw::M3, "M3", ScrewSizes { clearance: 3.4, pilot: 2.5, countersink: 6.92, standoff: 6.5, column: 5.9 }),
];

/// The sizes until 2026-12-05 (countersinks 4, 5 and 6, smaller than the heads): what a case
/// stored without its sizes was built with, and is built again with.
const SIZES_BEFORE_2026_12_05: [ScrewSizes; 3] = [
    ScrewSizes { clearance: 2.4, pilot: 1.7, countersink: 4.0, standoff: 5.5, column: 5.1 },
    ScrewSizes { clearance: 2.9, pilot: 2.1, countersink: 5.0, standoff: 6.0, column: 5.5 },
    ScrewSizes { clearance: 3.4, pilot: 2.5, countersink: 6.0, standoff: 6.5, column: 5.9 },
];

/// The largest head diameters the countersinks are made for (see `SIZES`).
pub const LARGEST_HEAD: [(Screw, f64); 3] = [(Screw::M2, 4.4), (Screw::M2_5, 5.5), (Screw::M3, 6.72)];

impl Screw {
    pub const ALL: [Screw; 3] = [Screw::M2, Screw::M2_5, Screw::M3];
    pub const DEFAULT: Screw = Screw::M2_5;

    fn row(&self) -> &'static (Screw, &'static str, ScrewSizes) {
        SIZES.iter().find(|(screw, ..)| screw == self).expect("every screw has its row")
    }

    /// The name as the dialog offers it and the parameters carry it: M2, M2.5, M3.
    pub fn name(&self) -> &'static str {
        self.row().1
    }

    pub fn from_name(name: &str) -> Option<Screw> {
        SIZES.iter().find(|(_, n, _)| *n == name).map(|(screw, ..)| *screw)
    }

    pub fn sizes(&self) -> ScrewSizes {
        self.row().2
    }

    /// The sizes a case stored before its sizes were kept was built with.
    pub fn sizes_before_2026_12_05(&self) -> ScrewSizes {
        SIZES_BEFORE_2026_12_05[Screw::ALL.iter().position(|s| s == self).expect("listed")]
    }

    /// How deep the 90 degree countersink goes: half of what it widens the hole by.
    pub fn countersink_depth(&self) -> f64 {
        let s = self.sizes();
        (s.countersink - s.clearance) / 2.0
    }

    /// The screw's nominal diameter: the least a board's hole must be for it to pass.
    pub fn nominal(&self) -> f64 {
        match self {
            Screw::M2 => 2.0,
            Screw::M2_5 => 2.5,
            Screw::M3 => 3.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds_the_starting_values() {
        let row = |s: Screw| {
            let z = s.sizes();
            (s.name(), z.clearance, z.pilot, z.countersink)
        };
        assert_eq!(row(Screw::M2), ("M2", 2.4, 1.7, 4.6));
        assert_eq!(row(Screw::M2_5), ("M2.5", 2.9, 2.1, 5.7));
        assert_eq!(row(Screw::M3), ("M3", 3.4, 2.5, 6.92));
    }

    #[test]
    fn standoff_and_column_keep_the_same_wall_round_their_holes() {
        for screw in Screw::ALL {
            let z = screw.sizes();
            assert!(((z.standoff - z.clearance) / 2.0 - 1.55).abs() < 1e-9, "{}", screw.name());
            assert!(((z.column - z.pilot) / 2.0 - 1.7).abs() < 1e-9, "{}", screw.name());
            // the standoff is the wider of the two: where it clears a wall, the column does
            assert!(z.standoff > z.column);
        }
    }

    #[test]
    fn names_read_back() {
        for screw in Screw::ALL {
            assert_eq!(Screw::from_name(screw.name()), Some(screw));
        }
        assert_eq!(Screw::from_name("M4"), None);
        assert_eq!(Screw::from_name("m3"), None);
    }

    #[test]
    fn the_countersink_is_as_deep_as_it_widens_the_hole_on_one_side() {
        assert!((Screw::M2.countersink_depth() - 1.1).abs() < 1e-9);
        assert!((Screw::M2_5.countersink_depth() - 1.4).abs() < 1e-9);
        assert!((Screw::M3.countersink_depth() - 1.76).abs() < 1e-9);
    }

    /// The review: countersinks of 4, 5 and 6 left standard heads standing 0.2 to 0.35 proud.
    #[test]
    fn every_countersink_takes_the_largest_head_and_0_2_more() {
        for (screw, head) in LARGEST_HEAD {
            assert!((screw.sizes().countersink - (head + 0.2)).abs() < 1e-9, "{}", screw.name());
        }
        // the sizes before stay as they were, for cases stored without theirs
        assert_eq!(Screw::M2_5.sizes_before_2026_12_05().countersink, 5.0);
        assert_eq!(Screw::M3.sizes_before_2026_12_05(), ScrewSizes { countersink: 6.0, ..Screw::M3.sizes() });
    }
}
