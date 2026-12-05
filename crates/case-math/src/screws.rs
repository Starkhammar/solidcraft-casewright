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
/// How far short of the pilot hole's end a screw's tip stays.
pub const PILOT_SPARE: f64 = 0.5;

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
    /// For a screw that goes `through` mm before it reaches a pilot hole `pilot` deep: at least
    /// 3 mm of thread in the plastic, at most 6, and its tip at least 0.5 mm short of the
    /// pilot's end (the review of 2026-12-05, S1).
    pub fn new(count: usize, screw: Screw, from_below: bool, through: f64, pilot: f64) -> ScrewNeed {
        let longest = ((through + MOST_BITE).ceil()).min((through + pilot - PILOT_SPARE + 1e-9).floor());
        let shortest = (through + LEAST_BITE - 1e-9).ceil();
        ScrewNeed { count, screw, from_below, shortest, longest }
    }

    /// The lengths sold that do, shortest first.
    pub fn standards(&self) -> Vec<f64> {
        STANDARD_LENGTHS.into_iter().filter(|&l| l >= self.shortest - 1e-9 && l <= self.longest + 1e-9).collect()
    }

    /// The lengths to buy, as text: "12 or 14 mm"; when no length sold does, the range with
    /// what to do.
    pub fn lengths(&self) -> String {
        let sold: Vec<String> = self.standards().iter().map(|l| shown(*l)).collect();
        match sold.len() {
            0 if self.shortest == self.longest => format!("{} mm (not a length sold: shorten a longer one)", shown(self.shortest)),
            0 if self.shortest < self.longest => format!("{} to {} mm (no length sold between: shorten a longer one)", shown(self.shortest), shown(self.longest)),
            0 => format!("at most {} mm (the column is too short for 3 mm of thread: raise Room above the board)", shown(self.longest)),
            _ => format!("{} mm", sold.join(" or ")),
        }
    }

    /// "4 M2.5 countersunk screws from below, 12 or 14 mm".
    pub fn text(&self) -> String {
        let what = if self.from_below { "countersunk" } else { "pan head" };
        let way = if self.from_below { "from below" } else { "from above" };
        let plural = if self.count == 1 { "screw" } else { "screws" };
        format!("{} {} {what} {plural} {way}, {}", self.count, self.screw.name(), self.lengths())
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
        // floor 2, standoff 5, board 1.6, the gap 0.2: 8.8 to the column's foot; pilot 10
        let need = spec.screws_needed();
        assert_eq!(need.len(), 1);
        assert_eq!((need[0].count, need[0].shortest, need[0].longest), (4, 12.0, 15.0));
        assert_eq!(spec.screws_text(), "screws: 4 M2.5 countersunk screws from below, 12 or 14 mm");
    }

    #[test]
    fn a_short_pilot_caps_the_length() {
        let need = ScrewNeed::new(2, Screw::M2, true, 8.8, 4.0);
        assert_eq!((need.shortest, need.longest), (12.0, 12.0));
        assert_eq!(need.text(), "2 M2 countersunk screws from below, 12 mm");
        let need = ScrewNeed::new(1, Screw::M3, false, 1.6, 9.0);
        assert_eq!(need.text(), "1 M3 pan head screw from above, 5 or 6 or 8 mm");
        // the review's Pi 4 with a HAT 11 mm over it: 21.4 through, pilot 4.8: 25 at most 25.7
        let need = ScrewNeed::new(4, Screw::M2_5, true, 21.4, 4.8);
        assert_eq!((need.shortest, need.longest, need.standards()), (25.0, 25.0, vec![25.0]));
        let need = ScrewNeed::new(1, Screw::M3, true, 23.5, 4.6);
        assert_eq!((need.shortest, need.longest), (27.0, 27.0));
        assert_eq!(need.lengths(), "27 mm (not a length sold: shorten a longer one)");
        let need = ScrewNeed::new(1, Screw::M3, true, 23.5, 3.0);
        assert!(need.lengths().starts_with("at most 26 mm"));
    }

    #[test]
    fn a_board_without_holes_takes_the_corner_columns_screws() {
        let spec = crate::layout::tests::no_holes(60.0, 30.0).settled().unwrap().layout(&[]).unwrap().0;
        let corners = spec.columns().len();
        assert!(corners >= 2);
        assert!(spec.screws_text().starts_with(&format!("screws: {corners} M2.5 countersunk screws from below")), "{}", spec.screws_text());
    }

    /// Every board of the catalogue with every add-on that stacks: the longest screw advised
    /// ends at least 0.5 mm short of its pilot hole's end (the review of 2026-12-05, S1).
    #[test]
    fn no_screw_advised_reaches_past_its_pilot() {
        use crate::catalogue::{Addon, BOARDS};
        let mut checked = 0;
        for board in BOARDS {
            for addon in Addon::ALL {
                let spec = CaseSpec { board: Some(board), addon, ..CaseSpec::default() }.board_applied();
                let spec = spec.with(&crate::field::STANDOFF_HEIGHT, spec.standoff_height().max(spec.standoff_needed()));
                let spec = if addon.stacked() { spec.with(&crate::field::ADDON_SPACING, addon.spacing().max(addon.least_spacing())) } else { spec };
                let Ok(settled) = spec.settled() else { continue };
                let openings = board.openings(settled.board_thickness());
                let Ok((laid, _)) = settled.layout(&openings) else { continue };
                for column in laid.columns() {
                    let need = ScrewNeed::new(1, laid.screw, true, laid.foot_of(&column), laid.pilot_of(&column));
                    for l in need.standards() {
                        assert!(l <= laid.foot_of(&column) + laid.pilot_of(&column) - PILOT_SPARE + 1e-9, "{} {}: {l}", board.id, addon.name());
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "{checked}");
    }
}
