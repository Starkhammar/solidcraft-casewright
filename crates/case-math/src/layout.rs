//! What a board with too few holes needs, decided with the openings.
//!
//! THE COVER is held by the screws in its columns. When the board's holes give no two columns at
//! least half the board's length apart (along it), columns are added in the case's corners: one
//! when the holes give a column, two on opposite ends when they give none. A corner column is
//! fused into its corner like a corner block; under it a square pillar stands in the base's
//! corner from the floor to the board's top, and a screw goes up from below through the floor
//! and the pillar into it. It stands outside the board's clearance: the case grows at one of
//! the corner's two walls by as much as the pillar needs, never at a wall with an opening (a
//! connector would be further from its opening by as much). Of the ways that do, the one with
//! the fewest corner columns and the least added floor is taken.
//!
//! THE BOARD is held by its screws. With fewer than two (no holes, or holes under 2 mm that take
//! locating pins), it rests on ledges and is held down by pressers: on each end wall, two near
//! the corners (one in the middle of a board under 14 mm wide). A ledge stands from the floor to
//! the board's underside, a presser comes down from the cover's top to 0.2 mm above the board's
//! top; both are fused to their wall and reach `SUPPORT_HOLD` past the board's edge when it has
//! slid the clearance away. The end walls are chosen because most boards without holes carry
//! their pin rows along the long sides (the ESP32 DevKits, XIAO, Pico, Pro Mini, Teensy). A
//! presser and its ledge are moved along the wall, as little as they can, to keep clear of the
//! openings there, the corner columns and the holes' standoffs and columns; where none can
//! stand, the opening that takes the last room is refused. A presser is joined to the top like
//! a column's web: an opening in the top keeps clear of it as of those.

use crate::case::{CaseSpec, Fix, HoleKind, Layout, Rect, APART, BACK, FRONT, LEFT, PIN_BELOW, REACH, RIGHT, SUPPORT_WIDTH};
use crate::field::{self, range_text};
use crate::opening::{Opening, Plan, Wall, POSITION};
use crate::{hundredths, rounded, shown, step_down, step_up, Refusal};

/// How far in from the board's corner a presser and its ledge start, along their wall.
pub const SUPPORT_INSET: f64 = 2.0;
/// How far a presser and its ledge keep from an opening on their wall (or over them in the top).
pub const SUPPORT_CLEAR: f64 = 0.5;
/// A board narrower than this has one presser and ledge in the middle of each end.
pub const TWO_SUPPORTS_FROM: f64 = 14.0;

pub(crate) const WALLS: [(usize, Wall); 4] = [(FRONT, Wall::Front), (BACK, Wall::Back), (LEFT, Wall::Left), (RIGHT, Wall::Right)];
const CORNER_NAMES: [&str; 4] = ["front left", "front right", "back left", "back right"];

/// Spans of centres along a wall: from `lo` to `hi`, less every span in `blocked` widened by
/// `half` each way.
fn free_centres(lo: f64, hi: f64, half: f64, blocked: &[(f64, f64)]) -> Vec<(f64, f64)> {
    // two lists swapped, not a new one for each block (asked at every sample of
    // `support_filter`, the new lists were much of the dialog hook's work: the tenth review)
    let mut spans = Vec::with_capacity(blocked.len() + 1);
    let mut next = Vec::with_capacity(blocked.len() + 1);
    spans.push((step_up(lo), step_down(hi)));
    for &(a0, a1) in blocked {
        let (below, above) = (step_down(a0 - half - 0.005), step_up(a1 + half + 0.005));
        next.clear();
        for &(s0, s1) in &spans {
            if s0 <= below.min(s1) + 1e-9 {
                next.push((s0, below.min(s1)));
            }
            if above.max(s0) <= s1 + 1e-9 {
                next.push((above.max(s0), s1));
            }
        }
        std::mem::swap(&mut spans, &mut next);
    }
    spans.retain(|(s0, s1)| s0 <= &(s1 + 1e-9));
    spans
}

/// The free centre nearest `nominal` from `lo` to `hi`, none when there is none.
pub(crate) fn nearest_free(lo: f64, hi: f64, half: f64, blocked: &[(f64, f64)], nominal: f64) -> Option<f64> {
    free_centres(lo, hi, half, blocked)
        .iter()
        .map(|&(s0, s1)| nominal.clamp(s0, s1))
        .min_by(|a, b| (a - nominal).abs().partial_cmp(&(b - nominal).abs()).expect("numbers"))
}

fn spans_text(spans: &[(f64, f64)]) -> String {
    let parts: Vec<String> = spans.iter().map(|&(a, b)| range_text(a, b)).collect();
    parts.join(", or ")
}

/// The field of Edit Case that chooses where the case grows for its corner columns.
pub const GROW_KEY: &str = "grow_at";
pub const GROW_TITLE: &str = "Grow at";
pub const GROW_AUTOMATIC: &str = "automatic";

/// A mask of grown walls by name: "Front", "Front and Back", "Front, Back and Left".
pub fn grow_name(mask: u8) -> String {
    let names: Vec<String> = WALLS.iter().filter(|(w, _)| mask & (1 << w) != 0).map(|(_, wall)| wall.name().to_string()).collect();
    crate::opening::and_list(&names)
}

/// Every choice of Grow at, in order: automatic, one wall, two, three, all four.
pub fn grow_choices() -> Vec<String> {
    let mut masks: Vec<u8> = (1..16).collect();
    masks.sort_by_key(|&m| (m.count_ones(), (0..4).filter(|w| m & (1 << w) != 0).collect::<Vec<u8>>()));
    std::iter::once(GROW_AUTOMATIC.to_string()).chain(masks.into_iter().map(grow_name)).collect()
}

/// A choice of Grow at read back: none for automatic.
pub fn grow_from_name(name: &str) -> Option<Option<u8>> {
    if name == GROW_AUTOMATIC {
        return Some(None);
    }
    (1..16u8).find(|&m| grow_name(m) == name).map(Some)
}

/// How a way of holding the cover ranks: columns, added floor, order, walls.
type Rank = (bool, usize, i64, bool, usize, usize);

impl CaseSpec {
    /// The case laid out for its openings, and the openings' plan: what `arranged` decides,
    /// then the cuts. The way every entry comes to what it builds.
    pub fn layout(&self, openings: &[Opening]) -> Result<(CaseSpec, Plan), Refusal> {
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        if let (Some(wall), Some(mask)) = (self.vents, self.grow_at) {
            if WALLS.iter().any(|(w, named)| *named == wall && mask & (1 << w) != 0 && !self.extra_holds_columns(*w)) {
                return Err(Refusal {
                    field: crate::opening::VENTS_KEY,
                    message: format!(
                        "Vents on the {} wall: the case grew at it for the columns in its corners: put them on another wall or the Top, or choose other walls with Edit Case's {GROW_TITLE}.",
                        wall.name()
                    ),
                });
            }
        }
        self.arranged(openings)?.with_openings_planned(openings)
    }

    /// The vents' slots and the plan of every opening, on a case arranged (`arranged`).
    fn with_openings_planned(self, openings: &[Opening]) -> Result<(CaseSpec, Plan), Refusal> {
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        let spec = self;
        let slots = match self.vents {
            Some(wall) => {
                let slots = spec.vent_slots(wall, openings, crate::opening::MOST_SLOTS);
                if slots.len() < crate::opening::LEAST_SLOTS {
                    return Err(spec.no_room_for_vents(wall, openings));
                }
                slots
            }
            None => Vec::new(),
        };
        let mut all = openings.to_vec();
        all.extend(slots);
        let plan = spec.openings_plan(&all)?;
        Ok((spec, plan))
    }

    /// The places vents have room on (at least `LEAST_SLOTS` slots), on a laid-out case.
    pub fn vents_offered(&self, openings: &[Opening]) -> Vec<Wall> {
        let grown = |wall: Wall| WALLS.iter().any(|(w, named)| *named == wall && self.layout.grow[*w] > 0.0);
        let boxes = self.cut_boxes(openings);
        [Wall::Top, Wall::Front, Wall::Back, Wall::Left, Wall::Right]
            .into_iter()
            .filter(|&w| !crate::budget::out() && !grown(w) && self.vent_slots_among(w, openings, &boxes, crate::opening::LEAST_SLOTS).len() >= crate::opening::LEAST_SLOTS)
            .collect()
    }

    fn no_room_for_vents(&self, wall: Wall, openings: &[Opening]) -> Refusal {
        // (the budget spent: the hook takes any refusal as unknown, so none is worked out)
        if crate::budget::out() {
            return crate::budget::refusal();
        }
        let named = |w: &Wall| if *w == Wall::Top { "the Top".to_string() } else { format!("the {} wall", w.name()) };
        let offered: Vec<String> = self.vents_offered(openings).iter().map(named).collect();
        let place = named(&wall);
        let instead = if offered.is_empty() { format!("choose {}", crate::opening::NO_VENTS) } else { format!("put them on {}, or choose {}", crate::opening::or_list(&offered), crate::opening::NO_VENTS) };
        Refusal {
            field: crate::opening::VENTS_KEY,
            message: format!(
                "Vents on {place} have room for fewer than {} slots ({} mm wide, {} mm apart) clear of the columns, webs, pressers and openings there: {instead}.",
                crate::opening::LEAST_SLOTS,
                shown(crate::opening::VENT_SLOT),
                shown(crate::opening::VENT_GAP)
            ),
        }
    }

    /// Whether the cover's columns hold it: two of them at least half the board's length apart
    /// along it.
    pub fn cover_held(&self) -> bool {
        self.columns_hold(&self.columns())
    }

    /// Whether these columns (the case's) hold the cover (`cover_held`).
    fn columns_hold(&self, columns: &[crate::case::Column]) -> bool {
        let xs: Vec<f64> = columns.iter().map(|c| self.column_centre(c).0).collect();
        let (lo, hi) = xs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        xs.len() >= 2 && hundredths(hi - lo) >= hundredths(self.board_length() / 2.0)
    }

    /// The case with its corner columns, its growth and its pressers and ledges for these
    /// openings (settled ones, on a settled case), or the refusal of what leaves no room.
    pub fn arranged(&self, openings: &[Opening]) -> Result<CaseSpec, Refusal> {
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        let spec = CaseSpec { layout: Layout::default(), ..*self };
        // the way of holding the cover depends on which walls have openings only, not on where
        // along them they are: so a refusal's places along a wall are the case's own
        let Some((chosen, held)) = spec.with_corner_columns(&spec.opened(openings), openings) else {
            return Err(spec.no_room_for_corner_columns(openings));
        };
        chosen.board_held(openings, held)
    }

    /// A way of holding the cover chosen (`with_corner_columns`), with the pressers and ledges
    /// placed for these openings (`held`: they already are).
    fn board_held(self, openings: &[Opening], held: bool) -> Result<CaseSpec, Refusal> {
        let chosen = self;
        if held || chosen.board_screws() >= 2 || chosen.no_board {
            return Ok(chosen);
        }
        if let Some(laid) = chosen.supports_placed(openings) {
            return Ok(laid);
        }
        // the first opening that leaves the pressers no room, when without openings they have it
        let free = chosen.supports_placed(&[]).is_some();
        if let Some(k) = (1..=openings.len()).find(|&k| free && chosen.supports_placed(&openings[..k]).is_none()) {
            let o = &openings[k - 1];
            if o.wall != Wall::Top {
                return Err(chosen.no_room_for_supports(Some(o), openings));
            }
        }
        // else the growth that openings on the long walls asked for took the room
        match openings.iter().rev().find(|o| matches!(o.wall, Wall::Front | Wall::Back)) {
            Some(o) if !free => Err(Refusal {
                field: "wall",
                message: format!(
                    "{} keeps the case from growing at {} for the columns in its corners, and growing elsewhere leaves the pressers and ledges no room: put it on another wall, or remove it.",
                    o.label(),
                    o.wall.phrase(),
                ),
            }),
            _ => Err(chosen.no_room_for_supports(None, openings)),
        }
    }

    /// The walls this layout grew at, as a mask (none grown: 0).
    pub fn grown_mask(&self) -> u8 {
        (0..4).filter(|&w| self.layout.grow[w] > 0.0).fold(0, |m, w| m | (1 << w))
    }

    /// The case as laid out for these openings with its growth kept: Grow at set to the walls
    /// it grew at (none when it did not grow).
    ///
    /// The walls are those of the way of holding the cover (`Layout::mask`), the walls it grew
    /// at by nothing included (their extra room holds the columns): kept as the walls it grew
    /// by more than nothing, the way with the columns where they were was no longer among
    /// Grow at's, and the next opening was refused with "growing there no longer holds the
    /// cover" (the ninth review's campaigns).
    pub fn growth_kept(&self) -> CaseSpec {
        let columns = self.layout.corner_columns.iter().any(|&c| c);
        let mask = if columns && self.layout.mask != 0 { self.layout.mask } else { self.grown_mask() };
        CaseSpec { grow_at: (mask != 0).then_some(mask), ..*self }
    }

    /// The choices of Grow at that work with these openings: automatic, and each set of walls
    /// a way of holding the cover grows at with which the case is laid out with its openings.
    /// Empty when the holes hold the cover: the case does not grow.
    pub fn grow_offered(&self, openings: &[Opening]) -> Vec<String> {
        let free = CaseSpec { grow_at: None, layout: Layout::default(), ..*self };
        if free.cover_held() {
            return Vec::new();
        }
        let mut masks: Vec<u8> = Vec::new();
        let mut tried: Vec<u8> = Vec::new();
        // each way is asked whether it works only when its Grow at is tried (`first_way`)
        let ways: Vec<CaseSpec> = free.corner_candidates(&free.opened(openings));
        for spec in ways.iter() {
            if crate::budget::out() {
                break;
            }
            let mask = spec.layout.mask;
            if tried.contains(&mask) {
                continue;
            }
            tried.push(mask);
            if self.lays_out_growing_at(mask, &ways, openings) {
                masks.push(mask);
            }
        }
        if masks.is_empty() {
            return Vec::new();
        }
        let names: Vec<String> = masks.iter().map(|&m| grow_name(m)).collect();
        grow_choices().into_iter().filter(|c| c == GROW_AUTOMATIC || names.contains(c)).collect()
    }

    /// Whether the case lays out with Grow at `mask`, as `layout` would with it, from the ways
    /// of holding the cover worked out once (`ways`, of the case with Grow at automatic): Grow
    /// at's choices are each such a layout, and working the ways out again for each was most of
    /// the dialog hook's fuel (the ninth review).
    fn lays_out_growing_at(&self, mask: u8, ways: &[CaseSpec], openings: &[Opening]) -> bool {
        let spec = CaseSpec { grow_at: Some(mask), layout: Layout::default(), ..*self };
        if let Some(wall) = spec.vents {
            if WALLS.iter().any(|(w, named)| *named == wall && mask & (1 << w) != 0 && !spec.extra_holds_columns(*w)) {
                return false;
            }
        }
        let mine: Vec<CaseSpec> = ways.iter().filter(|w| w.layout.mask == mask).map(|w| CaseSpec { grow_at: Some(mask), ..*w }).collect();
        let Some((chosen, held)) = spec.first_way(&mine, openings) else { return false };
        chosen.board_held(openings, held).and_then(|held| held.with_openings_planned(openings)).is_ok()
    }

    /// The walls that have openings.
    fn opened(&self, openings: &[Opening]) -> [bool; 4] {
        WALLS.map(|(_, wall)| openings.iter().any(|o| o.wall == wall) || self.vents == Some(wall))
    }

    /// Whether the extra room at a wall is at least what the case would grow there for corner
    /// columns: they stand in it, and the wall does not grow.
    pub fn extra_holds_columns(&self, wall: usize) -> bool {
        self.extra(wall) > 0.0 && self.extra(wall) + 1e-9 >= self.corner_column_place().1
    }

    /// The case with the fewest corner columns that hold the cover, and the least growth for
    /// them at walls without openings; none when no way does.
    fn with_corner_columns(&self, opened: &[bool; 4], openings: &[Opening]) -> Option<(CaseSpec, bool)> {
        self.first_way(&self.corner_candidates(opened), openings)
    }

    /// Of ways of holding the cover in order (`corner_candidates`), the one taken, and whether
    /// its pressers are already placed for these openings (`board_held` then keeps them).
    fn first_way(&self, candidates: &[CaseSpec], openings: &[Opening]) -> Option<(CaseSpec, bool)> {
        let clear = |spec: &CaseSpec| {
            let on_free: Vec<Opening> = openings
                .iter()
                .filter(|o| WALLS.iter().any(|(w, wall)| *wall == o.wall && spec.layout.mask & (1 << w) != 0 && spec.extra_holds_columns(*w)))
                .copied()
                .collect();
            on_free.is_empty() || spec.openings_plan(&on_free).is_ok()
        };
        // for a board on pressers, the first way that leaves them room without openings (asked
        // one by one, in order: placing them is the costly part); else the first way. Its
        // pressers are then placed with the openings and kept, for `board_held` (the ninth
        // review's fuel); a way without room for them without openings has none with them.
        // Ways that differ only in walls grown by nothing (their extra room holds the columns)
        // stand alike: one found not to hold the cover, or without room for the pressers, is
        // not asked again (the ninth review's campaigns: a board with no room for its pressers
        // asked all 40 ways twice, over the dialog hook's fuel)
        let pressers = self.board_screws() < 2 && !self.no_board;
        let on_walls = openings.iter().any(|o| o.wall != Wall::Top);
        let mut failed: Vec<([bool; 4], [f64; 4])> = Vec::new();
        let mut first: Option<CaseSpec> = None;
        for spec in candidates {
            if crate::budget::out() {
                return None;
            }
            let alike = (spec.layout.corner_columns, spec.layout.grow);
            if failed.contains(&alike) {
                continue;
            }
            if !spec.way_works() {
                failed.push(alike);
                continue;
            }
            if !clear(spec) {
                continue;
            }
            if !pressers {
                return Some((*spec, false));
            }
            first.get_or_insert(*spec);
            let Some(roomy) = spec.supports_placed(&[]) else {
                failed.push(alike);
                continue;
            };
            if !on_walls {
                return Some((roomy, true));
            }
            return Some(match spec.supports_placed(openings) {
                Some(held) => (held, true),
                None => (roomy, false),
            });
        }
        first.map(|spec| (spec, false))
    }

    /// The ways of holding the cover, best first: none added when the holes hold it; else the
    /// fewest corner columns, the least added floor (`with_corner_columns` then puts a way
    /// that leaves pressers room first).
    fn corner_candidates(&self, opened: &[bool; 4]) -> Vec<CaseSpec> {
        if self.cover_held() {
            return vec![*self];
        }
        let place = self.corner_column_place();
        let (_, grow) = place;
        // which walls' extra room holds the columns, once (`extra_holds_columns`, which works out
        // the columns' place again each time: asked in the loop below, it was most of a dear
        // dialog hook's work, the tenth review)
        let holds: [bool; 4] = std::array::from_fn(|w| self.extra(w) > 0.0 && self.extra(w) + 1e-9 >= grow);
        let area = self.inside_length() * self.inside_width();
        let screwed = self.board_screws() >= 2 || self.no_board;
        let sets: [&[usize]; 8] = [&[0], &[1], &[2], &[3], &[0, 3], &[1, 2], &[0, 1], &[2, 3]];
        let mut found: Vec<(Rank, CaseSpec)> = Vec::new();
        for (order, set) in sets.iter().enumerate() {
            for mask in 1..16usize {
                let grown = |w: usize| mask & (1 << w) != 0;
                // extra room at least the growth holds the corner columns there: that wall need
                // not grow, so an opening on it is no matter (the review of 2026-12-05, D1 mini)
                let free = |w: usize| holds[w];
                if (0..4).any(|w| grown(w) && opened[w] && !free(w)) {
                    continue;
                }
                // the walls of a corner: its end wall and its side wall
                let walls = |i: usize| [if i & 1 == 1 { RIGHT } else { LEFT }, if i & 2 == 2 { BACK } else { FRONT }];
                if !set.iter().all(|&i| walls(i).iter().any(|&w| grown(w))) {
                    continue;
                }
                if !(0..4).filter(|&w| grown(w)).all(|w| set.iter().any(|&i| walls(i).contains(&w))) {
                    continue;
                }
                let mut layout = Layout { corner_place: Some(place), mask: mask as u8, ..Layout::default() };
                for w in 0..4 {
                    layout.grow[w] = if grown(w) { rounded((grow - self.extra(w)).max(0.0)) } else { 0.0 };
                }
                for &i in set.iter() {
                    layout.corner_columns[i] = true;
                }
                if self.grow_at.is_some_and(|m| m as usize != mask) {
                    continue;
                }
                let spec = CaseSpec { layout, ..*self };
                let added = hundredths(spec.inside_length() * spec.inside_width() - area);
                // on a wall with openings only when nothing else holds the cover
                // (a wall whose extra room holds the columns does not grow: no matter; the
                // eighth review, D1 mini with extra room at the Left still grew at the Back)
                // (only for a board held by its screws: for one on pressers such a way is dearer
                // to lay out than the hook's fuel allows, as the plugin cases extra-room-pico and
                // extra-room-devkit-v1 found)
                let on_opened = (0..4).any(|w| grown(w) && opened[w] && !(screwed && free(w)));
                // and, as much added, one whose extra room holds them comes after a wall without
                // openings: the columns' corner blocks may meet its openings
                let on_free_opened = (0..4).any(|w| grown(w) && opened[w]);
                let key = (on_opened, set.len(), added, on_free_opened, order, mask);
                // (a way is copied and sorted without allocating: counted for the hook's budget)
                crate::budget::spend(1);
                found.push((key, spec));
            }
        }
        found.sort_by_key(|a| a.0);
        found.into_iter().map(|(_, spec)| spec).collect()
    }

    /// Whether a way of `corner_candidates` holds the cover with its columns clear of the rest:
    /// asked of the ways in order only as far as needed (asked of every way, it was most of a
    /// layout's cost, the ninth review: the dialog hook ran out of fuel).
    fn way_works(&self) -> bool {
        // the holes and columns worked out once for both questions (four times before, the
        // tenth review: most of the dialog hook's work for a board held by two holes)
        let holes = self.holes();
        let columns = self.columns_of(&holes);
        self.columns_hold(&columns) && self.columns_clear(&holes, &columns)
    }

    /// Whether the corner columns and their pillars keep clear of the holes' standoffs, columns
    /// and what holds them.
    #[cfg(test)]
    fn corner_columns_clear(&self) -> bool {
        let holes = self.holes();
        self.columns_clear(&holes, &self.columns_of(&holes))
    }

    /// `corner_columns_clear`, given the case's holes and columns.
    fn columns_clear(&self, holes: &[crate::case::Hole], columns: &[crate::case::Column]) -> bool {
        let screw = self.screw_sizes();
        let pillars = self.pillar_rects();
        // each corner column with what holds it, and each hole's base and cover, once
        let corners: Vec<Vec<Rect>> = columns
            .iter()
            .filter(|c| c.hole.is_none())
            .map(|c| {
                let (x, y) = self.column_centre(c);
                let mut rects = vec![Rect::round(x, y, screw.column)];
                rects.extend(self.hold_boxes(&c.corner, c.hold).into_iter().map(|b| self.world_rect(&c.corner, b)));
                rects
            })
            .collect();
        for hole in holes {
            let (base, hole_cover) = self.hole_rects(hole);
            if corners.iter().any(|cover| cover.iter().any(|r| hole_cover.iter().any(|s| r.near(s, APART)))) {
                return false;
            }
            if pillars.iter().any(|(_, r)| r.near(&base, APART)) {
                return false;
            }
        }
        // nor overlap each other: two corner columns on a short or narrow board would, and
        // the volumes count each on its own (the review of 2026-12-05, F3)
        for (i, a) in corners.iter().enumerate() {
            if corners[i + 1..].iter().any(|b| a.iter().any(|r| b.iter().any(|s| r.near(s, 0.0)))) {
                return false;
            }
        }
        for (i, (k, a)) in pillars.iter().enumerate() {
            if pillars[i + 1..].iter().any(|(l, b)| l != k && a.near(b, 0.0)) {
                return false;
            }
        }
        true
    }

    /// The refusal when no corner columns can be added: of the opening that took the last wall
    /// they could grow at, else of the holes.
    fn no_room_for_corner_columns(&self, openings: &[Opening]) -> Refusal {
        // (the budget spent: the hook takes any refusal as unknown, so none is worked out)
        if crate::budget::out() {
            return crate::budget::refusal();
        }
        // the growth is kept: an opening on a wall it grew at, or one that needs it elsewhere
        if let Some(mask) = self.grow_at {
            let free = CaseSpec { grow_at: None, ..*self };
            let grown = grow_name(mask);
            let on = openings.iter().find(|o| WALLS.iter().any(|(w, wall)| mask & (1 << w) != 0 && !self.extra_holds_columns(*w) && *wall == o.wall));
            let walls = if mask.count_ones() == 1 { "wall" } else { "walls" };
            // an opening on a wall whose extra room holds the columns, in the way of their
            // corner blocks: its own refusal, with the places it has (the ninth review's
            // campaigns: "growing there no longer holds the cover" did not say which opening)
            if on.is_none() {
                let spec = CaseSpec { layout: Layout::default(), ..*self };
                let way = spec.corner_candidates(&spec.opened(openings)).into_iter().find(|w| w.way_works());
                if let Some(Err(why)) = way.map(|w| w.openings_plan(openings)) {
                    return why;
                }
            }
            let (field, message) = match on {
                Some(o) => {
                    let elsewhere = if !crate::budget::plain() && free.layout(openings).is_ok() {
                        format!(", or choose other walls with Edit Case's {GROW_TITLE}")
                    } else {
                        String::new()
                    };
                    ("wall", format!("{} is on a wall the case grew at for the columns in its corners (the {grown} {walls}): put it on another wall{elsewhere}.", o.label()))
                }
                None => (GROW_KEY, format!("The case grew at the {grown} {walls} for the columns in its corners, and growing there no longer holds the cover: choose {GROW_AUTOMATIC} or other walls with Edit Case's {GROW_TITLE}.")),
            };
            return Refusal { field, message };
        }
        // only whether the case builds asked (`budget::plainly`: the dialog hook's trials, which
        // show the refusal's first sentence): the openings or the holes, without the search for
        // which opening and where else it could go (a layout for each, most of those trials' work)
        if crate::budget::plain() && !openings.is_empty() && self.with_corner_columns(&[false; 4], &[]).is_some() {
            return Refusal {
                field: "wall",
                message: "The openings leave no wall for the case to grow at for the columns in its corners, which hold the cover where the board's holes do not (the case never grows at a wall with openings).".into(),
            };
        }
        for k in 1..=openings.len() {
            if crate::budget::out() || crate::budget::plain() {
                break;
            }
            if self.with_corner_columns(&self.opened(&openings[..k]), &openings[..k]).is_some() {
                continue;
            }
            let o = &openings[k - 1];
            let others: Vec<&str> = WALLS
                .iter()
                .filter(|(_, wall)| *wall != o.wall)
                .filter(|(w, _)| {
                    let mut opened = self.opened(&openings[..k - 1]);
                    opened[*w] = true;
                    self.with_corner_columns(&opened, &openings[..k - 1]).is_some()
                })
                .map(|(_, wall)| wall.name())
                .collect();
            let fit = match others.as_slice() {
                [] => "remove an opening from another wall first".to_string(),
                [one] => format!("put it on the {one} wall"),
                [rest @ .., last] => format!("put it on the {} or {last} wall", rest.join(", ")),
            };
            return Refusal {
                field: "wall",
                message: format!(
                    "{} leaves no wall for the case to grow at for the columns in its corners, which hold the cover where the board's holes do not (the case never grows at a wall with openings): {fit}.",
                    o.label()
                ),
            };
        }
        Refusal {
            field: field::HOLE_LIST_KEY,
            message: format!(
                "The board's holes leave no corner of the case free for a column to hold the cover, and do not hold it themselves (two columns at least {} mm apart along the board): use holes within {} mm of the walls at both ends of the board.",
                shown(self.board_length() / 2.0),
                shown(REACH)
            ),
        }
    }

    /// The nominal centres of the pressers and ledges along an end wall, from the board's corner.
    fn support_nominal(&self) -> Vec<f64> {
        let (w, h) = (self.board_width(), SUPPORT_WIDTH / 2.0);
        if hundredths(w) >= hundredths(TWO_SUPPORTS_FROM) {
            vec![rounded(SUPPORT_INSET + h), rounded(w - SUPPORT_INSET - h)]
        } else {
            vec![rounded(w / 2.0)]
        }
    }

    /// Where on an end wall a presser's centre may be: over the board, and clear of the round
    /// inside corners.
    fn support_bounds(&self) -> (f64, f64) {
        let (w, h, r) = (self.board_width(), SUPPORT_WIDTH / 2.0, self.inside_corner_radius());
        (step_up(h.max(r - self.margin(FRONT) + h)), step_down(w - h.max(r - self.margin(BACK) + h)))
    }

    /// Where on the long walls the pair that holds an end (0 Left, 1 Right) may stand, its
    /// nominal centre and the span its centre may take: as near that end as it can, in that
    /// end's half of the board; at an end with an overhang, just inside it.
    fn side_bounds(&self, end: usize) -> (f64, (f64, f64)) {
        let (l, h, r) = (self.board_length(), SUPPORT_WIDTH / 2.0, self.inside_corner_radius());
        let lo = step_up(h.max(r - self.margin(LEFT) + h));
        let hi = step_down(l - h.max(r - self.margin(RIGHT) + h));
        if end == 0 {
            (rounded(SUPPORT_INSET + h), (lo, step_down(l / 2.0).min(hi)))
        } else if self.overhang() > 0.0 {
            let nominal = step_down(l - self.overhang() - h - SUPPORT_CLEAR);
            (nominal, (step_up(l / 2.0).max(lo), nominal.min(hi)))
        } else {
            (rounded(l - SUPPORT_INSET - h), (step_up(l / 2.0).max(lo), hi))
        }
    }

    /// What the openings on a wall take from a presser and ledge there.
    fn opening_blocks(&self, wall: usize, openings: &[Opening]) -> Vec<(f64, f64)> {
        let named = WALLS.iter().find(|(w, _)| *w == wall).map(|(_, n)| *n).expect("a wall");
        openings
            .iter()
            .filter(|o| o.wall == named)
            .map(|o| {
                let [u0, u1, ..] = o.extent();
                (u0 - SUPPORT_CLEAR, u1 + SUPPORT_CLEAR)
            })
            .collect()
    }

    /// The case's own parts a presser and ledge keep clear of, as rectangles (worked out once
    /// for the four walls: the dialog hook places pressers for many trials, the eighth review's
    /// fuel).
    fn part_rects(&self) -> Vec<Rect> {
        let (bx, by) = self.board_corner();
        let mut parts: Vec<Rect> = self.pillar_rects().into_iter().map(|(_, r)| r).collect();
        parts.extend(self.hold_rects());
        let screw = self.screw_sizes();
        for column in self.columns() {
            let (x, y) = self.column_centre(&column);
            parts.push(Rect::round(x, y, screw.column));
        }
        for hole in self.holes() {
            let (x, y) = self.hole_centre(&hole);
            parts.push(Rect::round(x, y, self.standoff_diameter_of(&hole)));
        }
        // the pin-header rows: no presser over them, no ledge under them
        for z in self.rows() {
            parts.push(Rect { x0: bx + z.x0, x1: bx + z.x1, y0: by + z.y0, y1: by + z.y1 });
        }
        parts
    }

    /// Of these parts, the spans along `wall` its pressers and ledges keep clear of.
    fn blocks_of(&self, parts: &[Rect], wall: usize) -> Vec<(f64, f64)> {
        let strip = self.support_rect(wall, 0.0, self.support_reach_at(wall));
        let (bx, by) = self.board_corner();
        let mut blocked = Vec::new();
        for r in parts {
            if wall == LEFT || wall == RIGHT {
                if hundredths(r.x0) < hundredths(strip.x1 + APART) && hundredths(strip.x0 - APART) < hundredths(r.x1) {
                    blocked.push((r.y0 - by - APART, r.y1 - by + APART));
                }
            } else if hundredths(r.y0) < hundredths(strip.y1 + APART) && hundredths(strip.y0 - APART) < hundredths(r.y1) {
                blocked.push((r.x0 - bx - APART, r.x1 - bx + APART));
            }
        }
        blocked
    }

    /// The case's own parts on each wall (Front, Back, Left, Right), each wall's worked out
    /// when first asked for.
    fn all_part_blocks(&self) -> PartBlocks {
        PartBlocks { rects: self.part_rects(), walls: Default::default() }
    }

    /// The centres on an end wall, each as near its nominal place as it can stand, among spans
    /// known to be blocked; none when one cannot stand.
    fn place_among(&self, blocked: &[(f64, f64)]) -> Option<Vec<f64>> {
        let h = SUPPORT_WIDTH / 2.0;
        let (lo, hi) = self.support_bounds();
        let mut blocked = blocked.to_vec();
        let mut placed = Vec::new();
        for nominal in self.support_nominal() {
            let best = nearest_free(lo, hi, h, &blocked, nominal)?;
            blocked.push((best - h - APART, best + h + APART));
            placed.push(rounded(best));
        }
        placed.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
        Some(placed)
    }

    /// The pressers and ledges for these openings: each end on its end wall, or when that has
    /// no room (or the end is an overhang) on the long walls near it; none when an end finds
    /// no room either way.
    fn supports_among(&self, parts: &PartBlocks, openings: &[Opening]) -> Option<Layout> {
        let mut layout = Layout { supports: [[None; 2]; 2], sides: [None; 2], ..self.layout };
        let h = SUPPORT_WIDTH / 2.0;
        let mut on_sides: Vec<(f64, f64)> = Vec::new();
        for (end, wall) in [(0, LEFT), (1, RIGHT)] {
            if !(end == 1 && self.overhang() > 0.0) {
                let mut blocked = parts.on(self, wall).clone();
                blocked.extend(self.opening_blocks(wall, openings));
                if let Some(placed) = self.place_among(&blocked) {
                    for (i, u) in placed.into_iter().enumerate() {
                        layout.supports[end][i] = Some(u);
                    }
                    continue;
                }
            }
            let mut blocked = on_sides.clone();
            for side in [FRONT, BACK] {
                blocked.extend(parts.on(self, side).iter().copied());
                blocked.extend(self.opening_blocks(side, openings));
            }
            let (nominal, (lo, hi)) = self.side_bounds(end);
            match nearest_free(lo, hi, h, &blocked, nominal) {
                Some(x) => {
                    let x = rounded(x);
                    on_sides.push((x - h - APART, x + h + APART));
                    layout.sides[end] = Some(x);
                }
                // a part on the board in that end's half to press on, with a post under it
                None if self.press_at(end).is_some() => layout.press[end] = true,
                None => return None,
            }
        }
        Some(layout)
    }

    /// The case with its pressers and ledges; none when one finds no room.
    fn supports_placed(&self, openings: &[Opening]) -> Option<CaseSpec> {
        if crate::budget::out() {
            return None;
        }
        let layout = self.supports_among(&self.all_part_blocks(), openings)?;
        Some(CaseSpec { layout, ..*self })
    }

    /// The refusal when an end of the board finds no room for its pressers and ledges: of the
    /// opening that took the last of it, with where it could go instead; else of the holes.
    fn no_room_for_supports(&self, blamed: Option<&Opening>, openings: &[Opening]) -> Refusal {
        // (the budget spent: the hook takes any refusal as unknown, so none is worked out)
        if crate::budget::out() {
            return crate::budget::refusal();
        }
        let Some(o) = blamed else {
            return Refusal {
                field: field::HOLE_LIST_KEY,
                message: format!(
                    "The board's holes and the corner columns leave no room for the pressers and ledges ({} mm wide) that hold the board at an end, on the end wall or on the long walls near it: use holes further from the board's ends.",
                    shown(SUPPORT_WIDTH),
                ),
            };
        };
        let spans = if crate::budget::plain() { Vec::new() } else { self.wall_places(o, openings) };
        let fit = if spans.is_empty() { "move another opening first".to_string() } else { format!("use a {} of {}", POSITION.title.to_lowercase(), spans_text(&spans)) };
        Refusal {
            field: POSITION.key,
            message: format!(
                "{} leaves no room for the pressers and ledges that hold the board at its ends ({} mm wide, {} mm clear of openings, on the end walls or else on the Front and Back walls near the ends): {fit}.",
                o.label(),
                shown(SUPPORT_WIDTH),
                shown(SUPPORT_CLEAR),
            ),
        }
    }

    /// Whether any place in `spans` fits by `support_filter`'s rule: the first clear of the
    /// pressers as they stand answers at once, and only then are the pressers moved (for the
    /// dialog's offer of walls: `wall_fits`).
    pub(crate) fn support_any(&self, o: &Opening, openings: &[Opening], spans: &[(f64, f64)]) -> bool {
        if spans.is_empty() {
            return false;
        }
        // (no board has no pressers: the campaigns of the ninth review, Add Opening's hook
        // tried every place of a No board case against pressers it has not, over its fuel)
        if self.board_screws() >= 2 || self.no_board || o.wall == Wall::Top {
            return true;
        }
        let others: Vec<Opening> = openings.iter().filter(|p| p.number != o.number).copied().collect();
        let parts = self.all_part_blocks();
        let Some(alone) = self.supports_among(&parts, &others) else { return false };
        let wall = WALLS.iter().find(|(_, w)| *w == o.wall).map(|(w, _)| *w).expect("a wall");
        let h = SUPPORT_WIDTH / 2.0;
        let near: Vec<f64> = CaseSpec { layout: alone, ..*self }.supports().into_iter().filter(|(w, _)| *w == wall).map(|(_, u)| u).collect();
        let samples: Vec<i64> = spans
            .iter()
            .flat_map(|&(from, to)| {
                let (a, b) = (hundredths(from), hundredths(to));
                (a..=b).step_by(25).chain(std::iter::once(b))
            })
            .collect();
        let clear = |at: i64| {
            let [u0, u1, ..] = Opening { position: at as f64 / 100.0, ..*o }.extent();
            near.iter().all(|c| c + h + 0.02 < u0 - SUPPORT_CLEAR || c - h - 0.02 > u1 + SUPPORT_CLEAR)
        };
        if samples.iter().any(|&k| clear(k)) {
            return true;
        }
        // An opening in an end wall moves only that end's pressers (the other end and the long
        // walls do not see it): when that end can be held from the long walls, any place does;
        // else a place does where the end wall keeps room for its pressers, asked of the end
        // wall alone (the campaigns of the ninth review: asked with every presser at every
        // quarter millimetre, Add Opening's hook ran over its fuel)
        let end = match wall {
            LEFT => Some(0),
            RIGHT => Some(1),
            _ => None,
        };
        if let Some(end) = end {
            let span = self.board_width();
            let blocker = Opening { position: span / 2.0, width: span + 2.0 * self.margin(FRONT) + 2.0 * self.margin(BACK) + 20.0, ..*o };
            let mut with = others.clone();
            with.push(blocker);
            if self.supports_among(&parts, &with).is_some() {
                return true;
            }
            if end == 1 && self.overhang() > 0.0 {
                return false;
            }
            let own = parts.on(self, wall);
            let mut with = others.clone();
            with.push(*o);
            let last = with.len() - 1;
            return samples.iter().any(|&k| {
                if crate::budget::out() {
                    return false;
                }
                with[last] = Opening { position: k as f64 / 100.0, ..*o };
                let mut blocked = own.clone();
                blocked.extend(self.opening_blocks(wall, &with));
                self.place_among(&blocked).is_some()
            });
        }
        !self.support_filter(o, openings, spans, false).is_empty()
    }

    /// Of these spans of positions along the opening's wall, the ones where the opening leaves
    /// the pressers and ledges room, the other openings kept. All of them for a case whose board
    /// is held by screws, and for an opening in the top (it keeps clear of the pressers).
    pub(crate) fn support_filter(&self, o: &Opening, openings: &[Opening], spans: &[(f64, f64)], across: bool) -> Vec<(f64, f64)> {
        // (no board has no pressers: the campaigns of the ninth review, Add Opening's hook
        // tried every place of a No board case against pressers it has not, over its fuel)
        if self.board_screws() >= 2 || self.no_board || o.wall == Wall::Top {
            return spans.to_vec();
        }
        let parts = self.all_part_blocks();
        let mut others: Vec<Opening> = openings.iter().filter(|p| p.number != o.number).copied().collect();
        // without the opening: where it does not come near these, they stand as they are
        let Some(alone) = self.supports_among(&parts, &others) else { return Vec::new() };
        let wall = WALLS.iter().find(|(_, w)| *w == o.wall).map(|(w, _)| *w).expect("a wall");
        let h = SUPPORT_WIDTH / 2.0;
        let near: Vec<f64> = CaseSpec { layout: alone, ..*self }.supports().into_iter().filter(|(w, _)| *w == wall).map(|(_, u)| u).collect();
        others.push(*o);
        let last = others.len() - 1;
        let mut fits = |at: f64| {
            others[last] = if across { Opening { across: at, ..*o } } else { Opening { position: at, ..*o } };
            let [u0, u1, ..] = others[last].extent();
            let clear = near.iter().all(|c| c + h + 0.02 < u0 - SUPPORT_CLEAR || c - h - 0.02 > u1 + SUPPORT_CLEAR);
            clear || self.supports_among(&parts, &others).is_some()
        };
        // tried every millimetre (what an opening leaves a presser, or takes from it, is never
        // narrower than the presser, 3 mm; every quarter millimetre, as until the tenth review,
        // was four times the fuel for the same answer), each end of what fits then found to the
        // hundredth by halving
        let mut kept: Vec<(f64, f64)> = Vec::new();
        for &(from, to) in spans {
            let (a, b) = (hundredths(from), hundredths(to));
            let mut samples: Vec<i64> = (a..=b).step_by(100).collect();
            if samples.last() != Some(&b) {
                samples.push(b);
            }
            // (none once the dialog hook's budget is spent: the hook takes the answer as unknown)
            let ok: Vec<bool> = samples.iter().map(|&k| !crate::budget::out() && fits(k as f64 / 100.0)).collect();
            let mut i = 0;
            while i < samples.len() {
                if !ok[i] {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j + 1 < samples.len() && ok[j + 1] {
                    j += 1;
                }
                // the first that fits after samples[i - 1], the last before samples[j + 1]
                let mut lo = samples[i];
                if i > 0 {
                    let mut bad = samples[i - 1];
                    while lo - bad > 1 && !crate::budget::out() {
                        let mid = (lo + bad) / 2;
                        if fits(mid as f64 / 100.0) { lo = mid } else { bad = mid }
                    }
                }
                let mut hi = samples[j];
                if j + 1 < samples.len() {
                    let mut bad = samples[j + 1];
                    while bad - hi > 1 && !crate::budget::out() {
                        let mid = (hi + bad) / 2;
                        if fits(mid as f64 / 100.0) { hi = mid } else { bad = mid }
                    }
                }
                kept.push((lo as f64 / 100.0, hi as f64 / 100.0));
                i = j + 1;
            }
        }
        kept
    }

    /// What the person should know about how the board and the cover are held.
    pub fn layout_notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        let screw = self.screw.name();
        let holes = self.holes();
        let from_above: Vec<String> = holes.iter().filter(|h| h.fix == Fix::FromAbove).map(|h| h.number.to_string()).collect();
        if !from_above.is_empty() {
            let (which, is, each) = if from_above.len() == 1 {
                (format!("Hole {}", from_above[0]), "is", "it")
            } else {
                (format!("Holes {}", crate::opening::and_list(&from_above)), "are", "each")
            };
            notes.push(format!(
                "{which} {is} more than {} mm from every wall, too far for a column: {each} stands on a standoff with a pilot hole {} mm deep for a short {screw} screw from above through the board, and has no column over it.",
                shown(REACH),
                shown(self.standoff_pilot_depth())
            ));
        }
        if self.pins() && !holes.is_empty() {
            notes.push(format!(
                "The board's holes are under {} mm: each standoff carries a locating pin {} mm thick instead of a screw.",
                shown(PIN_BELOW),
                shown(self.pin_diameter())
            ));
        }
        let corners: Vec<&str> = (0..4).filter(|&i| self.layout.corner_columns[i]).map(|i| CORNER_NAMES[i]).collect();
        if !corners.is_empty() {
            let why = match (self.kind, holes.is_empty()) {
                _ if self.no_board => "the case has no board".to_string(),
                (HoleKind::None, _) | (_, true) => "the board has no holes".to_string(),
                _ => format!(
                    "the board's holes give no two columns {} mm or more apart along it",
                    shown(self.board_length() / 2.0)
                ),
            };
            let it = if corners.len() == 1 { "it" } else { "them" };
            let larger: Vec<String> = WALLS.iter().filter(|(w, _)| self.layout.grow[*w] > 0.0).map(|(w, wall)| format!("{} mm larger at the {} wall", shown(self.layout.grow[*w]), wall.name())).collect();
            let room: Vec<String> = WALLS.iter().filter(|(w, _)| self.extra(*w) > 0.0 && self.layout.grow[*w] <= 0.0 && grown_for_columns(self, *w)).map(|(_, wall)| wall.name().to_string()).collect();
            let mut tail = String::new();
            if !larger.is_empty() {
                tail += &format!(" For {it}, the case is {}.", crate::opening::and_list(&larger));
            }
            if !room.is_empty() {
                tail += &format!(" {} in the extra room at the {} {}.", if corners.len() == 1 { "It stands" } else { "They stand" }, crate::opening::and_list(&room), if room.len() == 1 { "wall" } else { "walls" });
            }
            notes.push(format!(
                "The cover is held by {} in the case's {} {}, with {screw} screws from below through the base's corners, since {why}.{tail}",
                if corners.len() == 1 { "a column" } else { "columns" },
                crate::opening::and_list(&corners.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                if corners.len() == 1 { "corner" } else { "corners" },
            ));
        }
        let supports = self.supports();
        if !supports.is_empty() {
            let mut where_: Vec<String> = Vec::new();
            for (end, name) in [(0, "Left"), (1, "Right")] {
                let at: Vec<String> = self.layout.supports[end].iter().flatten().map(|u| shown(*u)).collect();
                if !at.is_empty() {
                    where_.push(format!("on the {name} wall at {} mm across", crate::opening::and_list(&at)));
                }
                if let Some(x) = self.layout.sides[end] {
                    where_.push(format!("on the Front and Back walls at {} mm along", shown(x)));
                }
            }
            notes.push(format!(
                "The board is held by fewer than two screws: it rests on {n} ledges and is held down by {n} pressers that come to {} mm above it, {} from the board's corner.",
                shown(crate::case::FOOT_GAP),
                where_.join(" and "),
                n = supports.len()
            ));
            if self.overhang() > 0.0 && self.layout.sides[1].is_some() {
                notes.push(format!(
                    "Nothing presses on the board's last {} mm at the Right end (the overhang): that end is held from the Front and Back walls just inside it.",
                    shown(self.overhang())
                ));
            }
            let nominal = self.support_nominal();
            let mut moved: Vec<String> = Vec::new();
            for (end, name) in [(0, "Left"), (1, "Right")] {
                for u in self.layout.supports[end].iter().flatten() {
                    if !nominal.iter().any(|n| hundredths(*n) == hundredths(*u)) {
                        moved.push(format!("{} mm on the {name} wall", shown(*u)));
                    }
                }
                if let Some(x) = self.layout.sides[end] {
                    if !(end == 1 && self.overhang() > 0.0) {
                        moved.push(format!("those of the {name} end to the Front and Back walls at {} mm", shown(x)));
                    }
                }
            }
            if !moved.is_empty() {
                notes.push(format!(
                    "Pressers and ledges were moved from their places ({} mm from the board's corners on the end walls) to keep clear of openings, columns or standoffs: {}.",
                    shown(nominal[0]),
                    crate::opening::and_list(&moved)
                ));
            }
        }
        for (end, name) in [(0, "Left"), (1, "Right")] {
            if let (true, Some(p)) = (self.layout.press[end], self.press_at(end)) {
                notes.push(format!(
                    "The board's {name} end is held by a pad from the cover's top that ends {} mm above the part at {}, {} mm on the board ({} mm high), and a post under the board at {} mm along: the pin rows along its long edges leave no room for pressers there.",
                    shown(crate::case::FOOT_GAP),
                    shown(p.x),
                    shown(p.y),
                    shown(p.top),
                    shown(p.post_x)
                ));
            }
        }
        if self.addon.stacked() {
            let screw = self.screw.name();
            let through = self.floor() + self.standoff_height() + self.board_thickness() + self.stack() + crate::case::FOOT_GAP;
            let column = self.columns().into_iter().find(|c| c.hole.is_some());
            let pilot = column.map_or(0.0, |c| self.pilot_of(&c));
            let need = crate::screws::ScrewNeed::new(1, self.screw, true, through, pilot);
            notes.push(format!(
                "The {} stands on spacers {} mm long at the board's holes (print them or buy {screw} spacers); the screws from below go through floor, standoff, both boards and a spacer ({} mm) and then up to {} mm into the column: use {screw} screws {}.",
                self.addon.name(),
                shown(self.addon_spacing()),
                shown(through),
                shown(pilot),
                need.lengths(),
            ));
        }
        notes
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::field::*;
    use crate::opening::Shape;
    use crate::screw::Screw;

    /// The makers' boards (docs: the catalogue's records).
    pub(crate) fn uno() -> CaseSpec {
        CaseSpec { screw: Screw::M3, ..CaseSpec::default() }
            .with(&BOARD_LENGTH, 68.58)
            .with(&BOARD_WIDTH, 53.34)
            .with(&HOLE_DIAMETER, 3.2)
            .with_holes(&[(13.97, 2.54), (15.24, 50.8), (66.04, 7.62), (66.04, 35.56)])
    }

    pub(crate) fn mega() -> CaseSpec {
        CaseSpec { screw: Screw::M3, ..CaseSpec::default() }.with(&BOARD_LENGTH, 101.6).with(&BOARD_WIDTH, 53.34).with_holes(&[
            (13.97, 2.54),
            (15.24, 50.8),
            (66.04, 7.62),
            (66.04, 35.56),
            (90.17, 50.8),
            (96.52, 2.54),
        ])
    }

    pub(crate) fn d1_mini() -> CaseSpec {
        CaseSpec { screw: Screw::M2, ..CaseSpec::default() }
            .with(&BOARD_LENGTH, 34.3)
            .with(&BOARD_WIDTH, 25.4)
            .with(&HOLE_DIAMETER, 2.0)
            .with(&CORNER_RADIUS, 2.5)
            .with_holes(&[(31.01, 2.5), (31.01, 22.9)])
    }

    pub(crate) fn no_holes(length: f64, width: f64) -> CaseSpec {
        CaseSpec { kind: HoleKind::None, ..CaseSpec::default() }.with(&BOARD_LENGTH, length).with(&BOARD_WIDTH, width).with(&CORNER_RADIUS, 2.5)
    }

    fn opening(number: u32, wall: Wall, position: f64, width: f64) -> Opening {
        Opening { number, wall, shape: Shape::Rectangle, width, height: 4.0, position, above: 0.0, ..Opening::default() }.settled().unwrap()
    }

    #[test]
    fn the_uno_s_four_holes_hold_board_and_cover_without_more() {
        let spec = uno().settled().unwrap().arranged(&[]).unwrap();
        assert_eq!(spec.layout, Layout::default());
        let fixes: Vec<Fix> = spec.holes().iter().map(|h| h.fix).collect();
        use crate::case::Hold::*;
        assert_eq!(fixes, [Fix::Column(WebToSideWall), Fix::Column(WebToSideWall), Fix::Column(CornerBlock), Fix::Column(WebToEndWall)]);
        assert!(spec.layout_notes().is_empty());
    }

    #[test]
    fn the_mega_s_hole_in_the_middle_is_screwed_from_above() {
        let spec = mega().settled().unwrap().arranged(&[]).unwrap();
        assert_eq!(spec.layout, Layout::default());
        let free: Vec<usize> = spec.holes().iter().filter(|h| h.fix == Fix::FromAbove).map(|h| h.number).collect();
        assert_eq!(free, [4]);
        assert_eq!(spec.columns().len(), 5);
        assert_eq!(
            spec.layout_notes(),
            ["Hole 4 is more than 10 mm from every wall, too far for a column: it stands on a standoff with a pilot hole 6.2 mm deep for a short M3 screw from above through the board, and has no column over it."]
        );
    }

    #[test]
    fn the_d1_mini_s_two_holes_at_one_end_get_a_corner_column_at_the_other() {
        let spec = d1_mini().settled().unwrap().arranged(&[]).unwrap();
        assert_eq!(spec.layout.corner_columns.iter().filter(|c| **c).count(), 1);
        assert!(spec.cover_held());
        // grown at the left end, the one without the holes
        assert!(spec.layout.grow[LEFT] > 0.0 && spec.layout.grow[RIGHT] == 0.0);
        assert_eq!(spec.board_screws(), 2);
        assert!(spec.supports().is_empty());
        // with the USB opening on the Left wall the case grows at the Front or Back instead
        let usb = opening(1, Wall::Left, 12.7, 10.0);
        let spec = d1_mini().settled().unwrap().arranged(&[usb]).unwrap();
        assert_eq!(spec.layout.grow[LEFT], 0.0);
        assert!(spec.layout.grow[FRONT] > 0.0 || spec.layout.grow[BACK] > 0.0);
        assert!(spec.cover_held());
    }

    #[test]
    fn a_board_without_holes_gets_two_corner_columns_ledges_and_pressers() {
        let spec = no_holes(20.96, 17.78).settled().unwrap().arranged(&[]).unwrap();
        assert_eq!(spec.layout.corner_columns.iter().filter(|c| **c).count(), 2);
        assert!(spec.cover_held());
        assert_eq!(spec.supports().len(), 4);
        // a USB-C opening in the middle of the Left wall moves the pressers there aside
        let usb = opening(1, Wall::Left, 8.89, 10.0);
        let spec = no_holes(20.96, 17.78).settled().unwrap().arranged(&[usb]).unwrap();
        assert_eq!(spec.layout.grow[LEFT], 0.0);
        for (wall, u) in spec.supports() {
            if wall == LEFT {
                assert!(u + SUPPORT_WIDTH / 2.0 <= 8.89 - 5.0 - SUPPORT_CLEAR + 1e-9 || u - SUPPORT_WIDTH / 2.0 >= 8.89 + 5.0 + SUPPORT_CLEAR - 1e-9, "{u}");
            }
        }
        assert!(spec.layout_notes().iter().any(|n| n.starts_with("Pressers and ledges were moved")), "{:?}", spec.layout_notes());
    }

    #[test]
    fn an_end_wall_without_room_holds_its_end_from_the_long_walls() {
        // a narrow board: one presser in the middle of each end; an opening as wide as the end
        let spec = no_holes(30.0, 12.0).settled().unwrap();
        let wide = opening(1, Wall::Right, 6.0, 12.0);
        let laid = spec.arranged(&[wide]).unwrap();
        assert_eq!(laid.layout.supports[1], [None, None]);
        let x = laid.layout.sides[1].unwrap();
        assert!((15.0..=28.5).contains(&x), "{x}");
        assert!(laid.layout_notes().iter().any(|n| n.contains("those of the Right end to the Front and Back walls")), "{:?}", laid.layout_notes());
        // with the long walls taken there too, the last opening is refused with where it fits
        let front = opening(2, Wall::Front, 22.0, 14.0);
        let refusal = spec.arranged(&[wide, front]).unwrap_err();
        assert_eq!(refusal.field, "position");
        assert!(refusal.message.starts_with("Opening 2 on the Front wall leaves no room for the pressers and ledges"), "{}", refusal.message);
        let (_, range) = refusal.message.rsplit_once(": use a position along the wall of ").unwrap();
        let first: f64 = range.split(' ').next().unwrap().parse().unwrap();
        assert!(spec.arranged(&[wide, Opening { position: first, ..front }]).is_ok());
    }

    #[test]
    fn an_overhang_is_held_from_the_long_walls_just_inside_it() {
        // the ESP32-DevKitC: 48.26 board, the module's antenna 6.04 past it
        let spec = no_holes(54.3, 27.94).with(&OVERHANG, 6.04).settled().unwrap().arranged(&[]).unwrap();
        assert_eq!(spec.layout.supports[1], [None, None]);
        assert_eq!(spec.layout.sides[1], Some(46.26));
        assert!(spec.layout.supports[0][0].is_some());
        assert_eq!(
            no_holes(40.0, 27.94).with(&OVERHANG, 30.0).settled().unwrap_err().message,
            "Overhang at the far end 30 mm is too large for a board 40 mm long (the pressers stand inside it, in the board's far half): use 0 to 18 mm."
        );
    }

    #[test]
    fn a_board_slides_no_more_than_the_clearance_where_the_case_grew() {
        // the review of 2026-12-05 (F1): at clearance 8 a board without holes slid 13.95 towards
        // the Front wall the case grew at; a stop now fills the grown strip
        for clearance in [1.0, 6.0, 8.0, 10.0] {
            let spec = CaseSpec { kind: HoleKind::None, ..CaseSpec::default() }.with(&field::CLEARANCE, clearance).settled().unwrap().arranged(&[]).unwrap();
            let stops = spec.stop_rects();
            let (_, by) = spec.board_corner();
            let (bx, _) = spec.board_corner();
            for w in (0..4).filter(|&w| spec.layout.grow[w] > 0.0) {
                let (_, r) = stops.iter().find(|(wall, _)| *wall == w).unwrap_or_else(|| panic!("no stop at wall {w} at clearance {clearance}"));
                let gap = match w {
                    FRONT => by - r.y1,
                    BACK => r.y0 - (by + spec.board_width()),
                    LEFT => bx - r.x1,
                    _ => r.x0 - (bx + spec.board_length()),
                };
                assert!((gap - clearance).abs() < 1e-9, "{gap} at clearance {clearance}");
            }
        }
    }

    #[test]
    fn corner_columns_never_overlap_on_a_short_board() {
        // the review of 2026-12-05 (F3): a board 10 long had two corner columns overlapping
        let spec = CaseSpec { screw: crate::Screw::M3, kind: HoleKind::None, ..CaseSpec::default() }.with(&field::BOARD_LENGTH, 10.0).settled().unwrap();
        let laid = spec.arranged(&[]).unwrap();
        let corners: Vec<usize> = (0..4).filter(|&i| laid.layout.corner_columns[i]).collect();
        assert_eq!(corners.len(), 2);
        assert!(laid.corner_columns_clear() && laid.cover_held());
        let pillars = laid.pillar_rects();
        assert!(pillars.iter().all(|(k, a)| pillars.iter().all(|(l, b)| k == l || !a.near(b, 0.0))), "{pillars:?}");
        let narrow = CaseSpec { screw: crate::Screw::M2, kind: HoleKind::None, ..CaseSpec::default() }
            .with(&field::BOARD_LENGTH, 11.31).with(&field::BOARD_WIDTH, 12.35).with(&field::CLEARANCE, 10.0).settled().unwrap();
        if let Ok(laid) = narrow.arranged(&[]) {
            assert!(laid.corner_columns_clear());
        }
    }

    #[test]
    fn corner_columns_never_grow_a_wall_with_an_opening() {
        let spec = no_holes(40.0, 20.0).settled().unwrap();
        let all = [opening(1, Wall::Left, 10.0, 4.0), opening(2, Wall::Right, 10.0, 4.0), opening(3, Wall::Front, 20.0, 4.0)];
        let arranged = spec.arranged(&all).unwrap();
        assert!(arranged.layout.grow[BACK] > 0.0);
        assert_eq!((arranged.layout.grow[LEFT], arranged.layout.grow[RIGHT], arranged.layout.grow[FRONT]), (0.0, 0.0, 0.0));
        let mut four = all.to_vec();
        four.push(opening(4, Wall::Back, 20.0, 4.0));
        let refusal = spec.arranged(&four).unwrap_err();
        assert_eq!(refusal.field, "wall");
        assert!(refusal.message.starts_with("Opening 4 on the Back wall leaves no wall for the case to grow at"), "{}", refusal.message);
    }

    #[test]
    fn locating_pins_for_holes_under_two_millimetres() {
        let nano = CaseSpec::default()
            .with(&BOARD_LENGTH, 43.18)
            .with(&BOARD_WIDTH, 17.78)
            .with(&HOLE_DIAMETER, 1.8)
            .with(&CORNER_RADIUS, 2.5)
            .with(&CLEARANCE, 1.0)
            .with_holes(&[(1.27, 1.27), (1.27, 16.51), (41.91, 1.27), (41.91, 16.51)]);
        let spec = nano.settled().unwrap().arranged(&[]).unwrap();
        assert!(spec.holes().iter().all(|h| h.fix == Fix::Pin));
        assert_eq!(spec.board_screws(), 0);
        assert!(spec.cover_held());
        assert!(spec.layout_notes()[0].starts_with("The board's holes are under 2 mm: each standoff carries a locating pin 1.6 mm thick"));
    }

    #[test]
    fn vents_are_slots_placed_by_rule_where_they_fit() {
        use crate::opening::{MOST_SLOTS, VENT_FROM, VENT_GAP, VENT_SLOT};
        let spec = CaseSpec { vents: Some(Wall::Top), ..CaseSpec::default() }.settled().unwrap();
        let (laid, plan) = spec.layout(&[]).unwrap();
        let slots: Vec<u32> = plan.made.iter().map(|(n, _)| *n).filter(|n| *n >= VENT_FROM).collect();
        assert_eq!(slots.len(), MOST_SLOTS, "a Pi-sized board takes the most");
        // each slot a box through the top, 2 wide, 2 apart, clear of the columns
        let vents = laid.vent_slots(Wall::Top, &[], MOST_SLOTS);
        for pair in vents.windows(2) {
            assert!((pair[1].position - pair[0].position - (VENT_SLOT + VENT_GAP)).abs() < 1e-9 || pair[1].position - pair[0].position > VENT_SLOT + VENT_GAP);
        }
        assert!(vents.iter().all(|o| o.width == VENT_SLOT && o.height == 30.0));
        // on a wall: up the wall, above the notch's limit
        for wall in [Wall::Front, Wall::Back, Wall::Left, Wall::Right] {
            let spec = CaseSpec { vents: Some(wall), ..CaseSpec::default() }.settled().unwrap();
            let (laid, _) = spec.layout(&[]).unwrap();
            let vents = laid.vent_slots(wall, &[], MOST_SLOTS);
            assert!(vents.len() >= 3, "{wall:?}");
            assert!(vents.iter().all(|o| o.above == crate::opening::VENT_ABOVE));
        }
        // a person's opening keeps its strip: no slot within 2.4 mm of it
        let mine = Opening { number: 1, wall: Wall::Front, shape: Shape::Rectangle, width: 10.0, height: 5.0, position: 42.5, above: 5.0, ..Opening::default() }.settled().unwrap();
        let spec = CaseSpec { vents: Some(Wall::Front), ..CaseSpec::default() }.settled().unwrap();
        let (laid, plan) = spec.layout(&[mine]).unwrap();
        assert!(plan.merged.is_empty());
        assert!(laid.vent_slots(Wall::Front, &[mine], MOST_SLOTS).iter().all(|o| o.position + 1.0 <= 37.5 - 2.4 || o.position - 1.0 >= 47.5 + 2.4));
    }

    #[test]
    fn vents_are_refused_where_fewer_than_three_fit_and_on_a_grown_wall() {
        // a low cover leaves no room for slots up its walls
        let low = CaseSpec { vents: Some(Wall::Front), ..CaseSpec::default() }.with(&ROOM_ABOVE, 6.0).settled().unwrap();
        let refusal = low.layout(&[]).unwrap_err();
        assert_eq!(refusal.field, "vents");
        assert!(refusal.message.starts_with("Vents on the Front wall have room for fewer than 3 slots"), "{}", refusal.message);
        assert!(refusal.message.ends_with("put them on the Top, or choose none."), "{}", refusal.message);
        // a wall the case grew at
        let d1 = CaseSpec { vents: Some(Wall::Left), grow_at: Some(1 << LEFT), ..d1_mini() }.settled().unwrap();
        assert!(d1.layout(&[]).unwrap_err().message.starts_with("Vents on the Left wall: the case grew at it"));
        // what is offered
        let spec = CaseSpec::default().settled().unwrap().layout(&[]).unwrap().0;
        assert_eq!(spec.vents_offered(&[]), [Wall::Top, Wall::Front, Wall::Back, Wall::Left, Wall::Right]);
        let low = low.arranged(&[]).unwrap();
        assert_eq!(low.vents_offered(&[]), [Wall::Top]);
    }

    #[test]
    fn extra_room_moves_the_board_and_a_stop_holds_a_board_on_ledges() {
        let spec = CaseSpec::default().with(&EXTRA_LEFT, 20.0).with(&EXTRA_ABOVE, 10.0).settled().unwrap();
        let (laid, _) = spec.layout(&[]).unwrap();
        assert_eq!((laid.outside_length(), laid.outside_height()), (111.0, 36.6));
        assert_eq!(laid.board_corner().0, 2.0 + 1.0 + 20.0);
        // the room above the board for its parts is the field's; the cover is higher by the extra
        assert_eq!((laid.room_asked(), laid.room_above()), (16.0, 26.0));
        // a stop in the extra strip, whatever holds the board: it slides no more than the clearance
        let stops = laid.stop_rects();
        assert!(stops.iter().any(|(w, r)| *w == LEFT && (laid.board_corner().0 - r.x1 - laid.clearance()).abs() < 1e-9), "{stops:?}");
        // a board without holes on ledges gets a stop in the extra room
        let ledges = CaseSpec { vents: None, ..no_holes(60.0, 30.0) }.with(&EXTRA_BACK, 25.0).settled().unwrap().layout(&[]).unwrap().0;
        let stops = ledges.stop_rects();
        assert!(stops.iter().any(|(w, r)| *w == BACK && (r.y1 - r.y0 - (25.0 + ledges.layout.grow[BACK] - crate::case::STOP_SHY)).abs() < 1e-9), "{stops:?}");
    }

    /// The rule: a board never slides more than the clearance, whatever the extra room and
    /// whatever holds it. Extra room at each wall in turn, on boards held by four screws, two,
    /// pins and ledges: a stop stands in the strip, its face the clearance from the board's edge.
    #[test]
    fn extra_room_never_lets_a_board_slide_more_than_the_clearance() {
        use crate::catalogue::Board;
        let boards = ["raspberry-pi-4b", "uno-r3", "nano-classic", "esp32-devkitc-v4", "lolin-d1-mini"];
        let mut specs = vec![("default".to_string(), CaseSpec::default())];
        let mut missing = Vec::new();
        for name in boards {
            let board = Board::find(name).unwrap_or_else(|| panic!("no board {name}"));
            specs.push((name.to_string(), CaseSpec { board: Some(board), ..CaseSpec::default() }.board_applied()));
        }
        for (name, spec) in specs {
            for (wall, field) in [(FRONT, &EXTRA_FRONT), (BACK, &EXTRA_BACK), (LEFT, &EXTRA_LEFT), (RIGHT, &EXTRA_RIGHT)] {
                for extra in [3.0, 20.0] {
                    let Ok(settled) = spec.with(field, extra).settled() else { continue };
                    let Ok((laid, _)) = settled.layout(&[]) else { continue };
                    let (bx, by) = laid.board_corner();
                    let (bx1, by1) = (bx + laid.board_length(), by + laid.board_width());
                    let gap = |r: &Rect| match wall {
                        FRONT => by - r.y1,
                        BACK => r.y0 - by1,
                        LEFT => bx - r.x1,
                        _ => r.x0 - bx1,
                    };
                    let stops: Vec<Rect> = laid.stop_rects().into_iter().filter(|(w, _)| *w == wall).map(|(_, r)| r).collect();
                    if !stops.iter().any(|r| (gap(r) - laid.clearance()).abs() < 1e-6) {
                        missing.push(format!("{name}, extra {extra} at wall {wall}: stops {stops:?}"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn a_case_without_a_board_is_its_inside_held_by_corner_columns() {
        let spec = CaseSpec { no_board: true, ..CaseSpec::default() }.with(&BOARD_LENGTH, 70.0).with(&BOARD_WIDTH, 40.0).settled().unwrap();
        let (laid, _) = spec.layout(&[]).unwrap();
        assert!(laid.holes().is_empty() && laid.stop_rects().is_empty());
        assert_eq!(laid.layout.supports, [[None; 2]; 2]);
        assert_eq!(laid.layout.sides, [None; 2]);
        assert!(laid.columns().len() >= 2, "corner columns hold the cover");
        // the inside is the size given, plus what the corner columns grew it by
        let inside = laid.outside_length() - 2.0 * laid.wall() - laid.layout.grow[LEFT] - laid.layout.grow[RIGHT];
        assert!((inside - 70.0).abs() < 1e-9, "{inside}");
        assert_eq!(laid.board_choice(), crate::catalogue::NO_BOARD);
        // what a board would set is not checked: a clearance out of range does not matter
        assert!(CaseSpec { no_board: true, ..CaseSpec::default() }.with(&CLEARANCE, 0.0).settled().is_ok());
        // vents and openings as usual
        let vented = CaseSpec { vents: Some(Wall::Top), ..spec };
        let round = Opening { number: 1, wall: Wall::Front, shape: Shape::Round, width: 8.0, position: 35.0, above: 6.0, ..Opening::default() }.settled().unwrap();
        let (_, plan) = vented.layout(&[round]).unwrap();
        assert!(plan.made.len() > 3 && plan.made[0].0 == 1);
    }

    /// Every board of the catalogue (with its own openings) and cases without a board, with
    /// vents in each place offered: the slots stand a strip or more apart and from the
    /// person's openings, merge with nothing, each cuts as a closed slot on its own (no note:
    /// clear of columns, webs, pressers, pads and the lip), and only places offered take them.
    #[test]
    fn vents_keep_their_strips_wherever_they_are_offered() {
        use crate::catalogue::BOARDS;
        use crate::opening::{LEAST_SLOTS, MOST_SLOTS, STRIP, VENT_FROM};
        let mut specs: Vec<(CaseSpec, Vec<Opening>)> = Vec::new();
        for board in BOARDS {
            let spec = CaseSpec { board: Some(board), ..CaseSpec::default() }.board_applied();
            let spec = spec.with(&STANDOFF_HEIGHT, spec.standoff_height().max(spec.standoff_needed()));
            if let Ok(settled) = spec.settled() {
                specs.push((settled, board.openings(settled.board_thickness())));
            }
        }
        for (l, w, h) in [(30.0, 20.0, 8.0), (60.0, 40.0, 20.0), (150.0, 90.0, 40.0)] {
            let spec = CaseSpec { no_board: true, ..CaseSpec::default() }.with(&BOARD_LENGTH, l).with(&BOARD_WIDTH, w).with(&ROOM_ABOVE, h);
            specs.push((spec.settled().unwrap(), Vec::new()));
        }
        let mut checked = 0;
        for (spec, openings) in specs {
            let Ok((laid, _)) = spec.layout(&openings) else { continue };
            let laid = laid.growth_kept();
            let offered = laid.arranged(&openings).unwrap().vents_offered(&openings);
            for place in [Wall::Top, Wall::Front, Wall::Back, Wall::Left, Wall::Right] {
                let vented = CaseSpec { vents: Some(place), ..laid };
                let result = vented.layout(&openings);
                assert_eq!(result.is_ok(), offered.contains(&place), "{:?} {place:?}: {:?}", spec.board.map(|b| b.id), result.err());
                let Ok((arranged, plan)) = result else { continue };
                let slots = arranged.vent_slots(place, &openings, MOST_SLOTS);
                assert!(slots.len() >= LEAST_SLOTS);
                assert!(plan.merged.iter().all(|(_, numbers)| numbers.iter().all(|n| *n < VENT_FROM)), "{:?} {place:?} {:?}", spec.board.map(|b| b.id), plan.merged);
                for (i, a) in slots.iter().enumerate() {
                    let [a0, a1, b0, b1] = a.extent();
                    for b in &slots[i + 1..] {
                        let [c0, c1, _, _] = b.extent();
                        assert!(c0.max(a0) - c1.min(a1) >= STRIP - 1e-9);
                    }
                    for o in openings.iter().filter(|o| o.wall == place) {
                        let [c0, c1, d0, d1] = o.extent();
                        assert!(c0.max(a0) - c1.min(a1) >= STRIP - 1e-9 || d0.max(b0) - d1.min(b1) >= STRIP - 1e-9);
                    }
                    let notes = arranged.openings_plan(&[*a]).unwrap().notes;
                    assert!(notes.is_empty(), "{:?} {place:?} {notes:?}", spec.board.map(|b| b.id));
                }
                checked += 1;
            }
        }
        assert!(checked > 50, "{checked}");
    }

    /// `wall_fits`' quick answer is the one the full search of places gives (the review of
    /// 2026-12-05, N1: the full search ran Add Opening's hook out of fuel).
    #[test]
    fn a_wall_fits_as_its_places_say() {
        let mut checked = 0;
        for clearance in [1.0, 4.0, 10.0] {
            for (l, w) in [(85.0, 56.0), (21.2, 59.86), (40.0, 20.0)] {
                let spec = CaseSpec { kind: HoleKind::None, ..CaseSpec::default() }.with(&CLEARANCE, clearance).with(&BOARD_LENGTH, l).with(&BOARD_WIDTH, w);
                let Ok(spec) = spec.settled() else { continue };
                let Ok((laid, _)) = spec.layout(&[]) else { continue };
                for wall in Wall::ALL {
                    for width in [4.0, 8.0, 20.0, 40.0] {
                        let o = Opening { number: 1, wall, shape: Shape::Rectangle, width, height: 4.0, position: 10.0, above: 4.0, ..Opening::default() };
                        let Ok(o) = o.settled() else { continue };
                        assert_eq!(laid.wall_fits(&o, &[]), !laid.wall_places(&o, &[]).is_empty(), "{clearance} {l} {w} {wall:?} {width}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 100);
    }
}
#[cfg(test)]
mod ninth_review_tests {
    use super::*;
    use crate::field::*;
    use crate::opening::Shape;

    /// The boards on pressers, with their own openings and extra room: `wall_fits`' quick answer
    /// for an end wall (asked of that wall alone) is the one the full search gives (the ninth
    /// review's campaigns: the full search ran Add Opening's hook out of fuel).
    #[test]
    fn an_end_wall_fits_as_its_places_say_with_other_openings() {
        let mut checked = 0;
        for b in crate::catalogue::BOARDS {
            for pins in b.pins_offered() {
                for extra in [0.0, 12.0] {
                    let spec = CaseSpec { board: Some(b), pins, ..CaseSpec::default() }.board_applied();
                    let spec = spec.with(&STANDOFF_HEIGHT, spec.standoff_height().max(spec.standoff_needed())).with(&EXTRA_FRONT, extra);
                    let Ok(spec) = spec.settled() else { continue };
                    if spec.board_screws() >= 2 {
                        continue;
                    }
                    let own = b.openings(spec.board_thickness());
                    let Ok((laid, _)) = spec.layout(&own) else { continue };
                    for wall in [Wall::Left, Wall::Right] {
                        for (width, above) in [(3.0, 0.0), (6.0, 2.0), (12.0, -2.0), (30.0, 1.0)] {
                            let o = Opening { number: 90, wall, shape: Shape::Rectangle, width, height: 3.0, position: 5.0, above, ..Opening::default() };
                            let Ok(o) = o.settled() else { continue };
                            let mut all = own.clone();
                            all.push(o);
                            assert_eq!(laid.wall_fits(&o, &all), !laid.wall_places(&o, &all).is_empty(), "{} {pins:?} {extra} {wall:?} {width}", b.id);
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert!(checked > 40, "{checked}");
    }

    /// The growth kept is the way's walls, those grown by nothing (extra room holds the columns)
    /// included: laid out again with it, the case keeps its corner columns (the ninth review's
    /// campaigns: kept as the walls grown by more than nothing, the next opening was refused
    /// with "growing there no longer holds the cover").
    #[test]
    fn the_growth_kept_keeps_the_way() {
        let mut checked = 0;
        for (l, w) in [(57.29, 81.07), (108.49, 60.93), (55.51, 21.55)] {
            for (f, e) in [(&EXTRA_FRONT, 10.0), (&EXTRA_BACK, 11.0), (&EXTRA_LEFT, 12.0), (&EXTRA_RIGHT, 19.0)] {
                let spec = CaseSpec { no_board: true, kind: HoleKind::None, ..CaseSpec::default() }.with(&BOARD_LENGTH, l).with(&BOARD_WIDTH, w).with(f, e);
                let Ok(spec) = spec.settled() else { continue };
                let Ok((laid, _)) = spec.layout(&[]) else { continue };
                let kept = laid.growth_kept();
                let Ok((again, _)) = CaseSpec { layout: Layout::default(), ..kept }.layout(&[]) else { panic!("{l} {w} {} {e}: refused with its growth kept", f.key) };
                assert_eq!(again.layout.corner_columns, laid.layout.corner_columns, "{l} {w} {} {e}", f.key);
                assert_eq!(again.layout.grow, laid.layout.grow, "{l} {w} {} {e}", f.key);
                checked += 1;
            }
        }
        assert!(checked >= 8, "{checked}");
    }
}

#[cfg(test)]
mod extra_room_tests {
    use super::*;
    use crate::field::*;
    /// Every board of the catalogue with each header choice it takes, and extra room at one
    /// side or above from 1 to 60 mm: a case that lays out without extra room lays out with it
    /// (the review of 2026-12-05, N4: a block or web became a web to the other wall and cut the
    /// board's own openings).
    #[test]
    fn extra_room_never_breaks_a_board_s_own_openings() {
        let mut bad = 0; let mut n = 0;
        for b in crate::catalogue::BOARDS {
          for pins in b.pins_offered() {
            let spec0 = CaseSpec { board: Some(b), pins, ..CaseSpec::default() }.board_applied();
            let spec0 = spec0.with(&STANDOFF_HEIGHT, spec0.standoff_height().max(spec0.standoff_needed()));
            let Ok(s0) = spec0.settled() else { continue };
            let ops = b.openings(s0.board_thickness());
            if s0.layout(&ops).is_err() { continue }
            for e in [1.0, 3.0, 6.0, 8.0, 11.0, 15.0, 22.0, 30.0, 60.0] {
                for f in [&EXTRA_LEFT, &EXTRA_FRONT, &EXTRA_RIGHT, &EXTRA_BACK, &EXTRA_ABOVE] {
                    n += 1;
                    let Ok(spec) = spec0.with(f, e).settled() else { bad += 1; eprintln!("SETTLE {} {} {e}", b.id, f.key); continue };
                    if let Err(r) = spec.layout(&ops) { bad += 1; eprintln!("{} {:?} {} {e} [{}] {}", b.id, pins, f.key, r.field, r.message); }
                }
            }
          }
        }
        assert_eq!(bad, 0, "of {n}");
        assert!(n > 1000);
    }
}

/// Whether a corner column stands by this wall (FRONT, BACK, LEFT, RIGHT).
fn grown_for_columns(spec: &CaseSpec, wall: usize) -> bool {
    (0..4).any(|i| spec.layout.corner_columns[i] && [if i & 1 == 1 { RIGHT } else { LEFT }, if i & 2 == 2 { BACK } else { FRONT }].contains(&wall))
}

/// The case's own parts a presser and ledge keep clear of, and their spans on each wall as
/// asked for (`CaseSpec::supports_among`).
struct PartBlocks {
    rects: Vec<Rect>,
    walls: [std::cell::OnceCell<Vec<(f64, f64)>>; 4],
}

impl PartBlocks {
    fn on(&self, spec: &CaseSpec, wall: usize) -> &Vec<(f64, f64)> {
        self.walls[wall].get_or_init(|| spec.blocks_of(&self.rects, wall))
    }
}
