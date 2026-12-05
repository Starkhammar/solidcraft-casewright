//! The screws a laid-out case needs and how long each may be: what the dialog's live line and
//! the reply tell the person to buy.
//!
//! A screw from below goes through the base (countersunk, its head flush with the underside) to
//! the column's foot, then into the column's pilot hole: at least 3 mm of thread in the plastic,
//! at most 6 mm and never past the pilot's end. A screw from above (a hole no wall can hold)
//! goes through the board into the standoff's pilot hole, by the same rule. A locating pin
//! takes no screw.

use crate::case::{CaseSpec, Fix};
use crate::screw::Screw;
use crate::shown;

/// Lengths screws are sold in (ISO 10642 and ISO 7045 for M2 to M3).
pub const STANDARD_LENGTHS: [f64; 16] = [3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 25.0, 30.0, 35.0, 40.0];

/// The least and most thread in the plastic.
pub const LEAST_BITE: f64 = 3.0;
pub const MOST_BITE: f64 = 6.0;

/// Screws of one kind and one length range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrewNeed {
    pub count: usize,
    pub screw: Screw,
    /// True for countersunk screws from below; false for pan heads from above.
    pub from_below: bool,
    pub shortest: f64,
    pub longest: f64,
}

impl ScrewNeed {
    /// For a screw that goes `through` mm before it reaches a pilot hole `pilot` deep.
    fn new(count: usize, screw: Screw, from_below: bool, through: f64, pilot: f64) -> ScrewNeed {
        let longest = ((through + MOST_BITE).ceil()).min((through + pilot + 1e-9).floor());
        let shortest = ((through + LEAST_BITE - 1e-9).ceil()).min(longest);
        ScrewNeed { count, screw, from_below, shortest, longest }
    }

    /// The standard length to buy: the shortest sold length in the range, if one is.
    pub fn standard(&self) -> Option<f64> {
        STANDARD_LENGTHS.into_iter().find(|&l| l >= self.shortest - 1e-9 && l <= self.longest + 1e-9)
    }

    /// "4 M2.5 countersunk screws from below, 12 mm (12 to 15 mm do)".
    pub fn text(&self) -> String {
        let what = if self.from_below { "countersunk" } else { "pan head" };
        let way = if self.from_below { "from below" } else { "from above" };
        let plural = if self.count == 1 { "screw" } else { "screws" };
        let range = if self.shortest == self.longest { format!("{} mm", shown(self.shortest)) } else { format!("{} to {} mm", shown(self.shortest), shown(self.longest)) };
        match self.standard() {
            Some(l) if self.shortest == self.longest => format!("{} {} {what} {plural} {way}, {} mm", self.count, self.screw.name(), shown(l)),
            Some(l) => format!("{} {} {what} {plural} {way}, {} mm ({range} do)", self.count, self.screw.name(), shown(l)),
            None => format!("{} {} {what} {plural} {way}, {range} (no length sold between: shorten a longer one)", self.count, self.screw.name()),
        }
    }
}

impl CaseSpec {
    /// The screws this case needs, on a laid-out case: the board's screws into columns, the
    /// corner columns' screws, the screws from above into standoffs.
    pub fn screws_needed(&self) -> Vec<ScrewNeed> {
        let mut needs: Vec<ScrewNeed> = Vec::new();
        let mut add = |need: ScrewNeed| match needs.iter_mut().find(|n| n.from_below == need.from_below && n.shortest == need.shortest && n.longest == need.longest) {
            Some(n) => n.count += need.count,
            None => needs.push(need),
        };
        for column in self.columns() {
            add(ScrewNeed::new(1, self.screw, true, self.foot_of(&column), self.pilot_of(&column)));
        }
        let above = self.holes().iter().filter(|h| h.fix == Fix::FromAbove).count();
        if above > 0 {
            add(ScrewNeed::new(above, self.screw, false, self.board_thickness(), self.standoff_pilot_depth()));
        }
        needs
    }

    /// The screws as one line: "screws: 4 M2.5 countersunk screws from below, 12 mm (12 to 15 mm
    /// do)"; "no screws" when locating pins and nothing else hold the board.
    pub fn screws_text(&self) -> String {
        let needs = self.screws_needed();
        if needs.is_empty() {
            return "no screws".into();
        }
        let texts: Vec<String> = needs.iter().map(ScrewNeed::text).collect();
        format!("screws: {}", texts.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_case_takes_four_screws_from_below() {
        let spec = CaseSpec::default().settled().unwrap().layout(&[]).unwrap().0;
        // floor 2, standoff 5, board 1.6, the gap 0.2: 8.8 to the column's foot
        let need = spec.screws_needed();
        assert_eq!(need.len(), 1);
        assert_eq!((need[0].count, need[0].shortest, need[0].longest), (4, 12.0, 15.0));
        assert_eq!(spec.screws_text(), "screws: 4 M2.5 countersunk screws from below, 12 mm (12 to 15 mm do)");
    }

    #[test]
    fn a_short_pilot_caps_the_length() {
        let need = ScrewNeed::new(2, Screw::M2, true, 8.8, 4.0);
        assert_eq!((need.shortest, need.longest), (12.0, 12.0));
        assert_eq!(need.text(), "2 M2 countersunk screws from below, 12 mm");
        let need = ScrewNeed::new(1, Screw::M2, true, 9.2, 3.5);
        assert_eq!((need.shortest, need.longest), (12.0, 12.0));
        let need = ScrewNeed::new(1, Screw::M3, false, 1.6, 9.0);
        assert_eq!(need.text(), "1 M3 pan head screw from above, 5 mm (5 to 8 mm do)");
        let need = ScrewNeed::new(1, Screw::M3, true, 14.2, 9.0);
        assert_eq!((need.shortest, need.longest, need.standard()), (18.0, 21.0, Some(18.0)));
        let need = ScrewNeed::new(1, Screw::M3, true, 23.5, 3.6);
        assert_eq!((need.shortest, need.longest, need.standard()), (27.0, 27.0, None));
    }

    #[test]
    fn a_board_without_holes_takes_the_corner_columns_screws() {
        let spec = crate::layout::tests::no_holes(60.0, 30.0).settled().unwrap().layout(&[]).unwrap().0;
        let corners = spec.columns().len();
        assert!(corners >= 2);
        assert!(spec.screws_text().starts_with(&format!("screws: {corners} M2.5 countersunk screws from below")), "{}", spec.screws_text());
    }
}
