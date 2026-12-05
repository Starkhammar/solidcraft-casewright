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

const WALLS: [(usize, Wall); 4] = [(FRONT, Wall::Front), (BACK, Wall::Back), (LEFT, Wall::Left), (RIGHT, Wall::Right)];
const CORNER_NAMES: [&str; 4] = ["front left", "front right", "back left", "back right"];

/// Spans of centres along a wall: from `lo` to `hi`, less every span in `blocked` widened by
/// `half` each way.
fn free_centres(lo: f64, hi: f64, half: f64, blocked: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut spans = vec![(step_up(lo), step_down(hi))];
    for &(a0, a1) in blocked {
        let (below, above) = (step_down(a0 - half - 0.005), step_up(a1 + half + 0.005));
        spans = spans
            .into_iter()
            .flat_map(|(s0, s1)| {
                let mut kept = Vec::new();
                if s0 <= below.min(s1) + 1e-9 {
                    kept.push((s0, below.min(s1)));
                }
                if above.max(s0) <= s1 + 1e-9 {
                    kept.push((above.max(s0), s1));
                }
                kept
            })
            .collect();
    }
    spans.retain(|(s0, s1)| s0 <= &(s1 + 1e-9));
    spans
}

fn spans_text(spans: &[(f64, f64)]) -> String {
    let parts: Vec<String> = spans.iter().map(|&(a, b)| range_text(a, b)).collect();
    parts.join(", or ")
}

/// How a way of holding the cover ranks: cramped for pressers, columns, added floor, order, walls.
type Rank = (usize, usize, i64, usize, usize);

impl CaseSpec {
    /// The case laid out for its openings, and the openings' plan: what `arranged` decides,
    /// then the cuts. The way every entry comes to what it builds.
    pub fn layout(&self, openings: &[Opening]) -> Result<(CaseSpec, Plan), Refusal> {
        let spec = self.arranged(openings)?;
        let plan = spec.openings_plan(openings)?;
        Ok((spec, plan))
    }

    /// Whether the cover's columns hold it: two of them at least half the board's length apart
    /// along it.
    pub fn cover_held(&self) -> bool {
        let xs: Vec<f64> = self.columns().iter().map(|c| self.column_centre(c).0).collect();
        let (lo, hi) = xs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        xs.len() >= 2 && hundredths(hi - lo) >= hundredths(self.board_length() / 2.0)
    }

    /// The case with its corner columns, its growth and its pressers and ledges for these
    /// openings (settled ones, on a settled case), or the refusal of what leaves no room.
    pub fn arranged(&self, openings: &[Opening]) -> Result<CaseSpec, Refusal> {
        let spec = CaseSpec { layout: Layout::default(), ..*self };
        // the way of holding the cover depends on which walls have openings only, not on where
        // along them they are: so a refusal's places along a wall are the case's own
        let Some(chosen) = spec.with_corner_columns(&spec.opened(openings)) else {
            return Err(spec.no_room_for_corner_columns(openings));
        };
        if chosen.board_screws() >= 2 {
            return Ok(chosen);
        }
        if let Some(laid) = chosen.supports_placed(openings) {
            return Ok(laid);
        }
        let wall = chosen.failing_wall(openings);
        // the first opening at the ends or in the top that leaves the pressers no room
        let named = if wall == LEFT { Wall::Left } else { Wall::Right };
        let ends: Vec<Opening> = openings.iter().filter(|o| o.wall == named).copied().collect();
        let free = chosen.place_supports(wall, &[]).is_some();
        if let Some(k) = (1..=ends.len()).find(|&k| free && chosen.place_supports(wall, &ends[..k]).is_none()) {
            return Err(chosen.no_room_for_supports(Some(&ends[k - 1]), wall, openings));
        }
        // else the growth that openings on the long walls asked for took the room
        match openings.iter().rev().find(|o| matches!(o.wall, Wall::Front | Wall::Back)) {
            Some(o) => Err(Refusal {
                field: "wall",
                message: format!(
                    "{} keeps the case from growing at {} for the columns in its corners, and growing elsewhere leaves the pressers and ledges on {} no room: put it on another wall, or remove it.",
                    o.label(),
                    o.wall.phrase(),
                    if wall == LEFT { Wall::Left.phrase() } else { Wall::Right.phrase() }
                ),
            }),
            None => Err(chosen.no_room_for_supports(None, wall, openings)),
        }
    }

    /// The end wall where a presser and ledge find no room, for these openings.
    fn failing_wall(&self, openings: &[Opening]) -> usize {
        if self.place_supports(LEFT, openings).is_none() {
            LEFT
        } else {
            RIGHT
        }
    }

    /// The walls that have openings.
    fn opened(&self, openings: &[Opening]) -> [bool; 4] {
        WALLS.map(|(_, wall)| openings.iter().any(|o| o.wall == wall))
    }

    /// The case with the fewest corner columns that hold the cover, and the least growth for
    /// them at walls without openings; none when no way does.
    fn with_corner_columns(&self, opened: &[bool; 4]) -> Option<CaseSpec> {
        self.corner_candidates(opened).into_iter().next()
    }

    /// The ways of holding the cover, best first: none added when the holes hold it; else the
    /// fewest corner columns, the least added floor.
    fn corner_candidates(&self, opened: &[bool; 4]) -> Vec<CaseSpec> {
        if self.cover_held() {
            return vec![*self];
        }
        let (_, grow) = self.corner_column_place();
        let area = self.inside_length() * self.inside_width();
        let sets: [&[usize]; 8] = [&[0], &[1], &[2], &[3], &[0, 3], &[1, 2], &[0, 1], &[2, 3]];
        let mut found: Vec<(Rank, CaseSpec)> = Vec::new();
        for (order, set) in sets.iter().enumerate() {
            for mask in 1..16usize {
                let grown = |w: usize| mask & (1 << w) != 0;
                if (0..4).any(|w| grown(w) && opened[w]) {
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
                let mut layout = Layout::default();
                for w in 0..4 {
                    layout.grow[w] = if grown(w) { grow } else { 0.0 };
                }
                for &i in set.iter() {
                    layout.corner_columns[i] = true;
                }
                let spec = CaseSpec { layout, ..*self };
                if !spec.cover_held() || !spec.corner_columns_clear() {
                    continue;
                }
                let added = hundredths(spec.inside_length() * spec.inside_width() - area);
                // for a board on pressers, a way that leaves them room comes first
                let cramped = spec.board_screws() < 2 && spec.supports_placed(&[]).is_none();
                let key = (cramped as usize, set.len(), added, order, mask);
                found.push((key, spec));
            }
        }
        found.sort_by_key(|a| a.0);
        found.into_iter().map(|(_, spec)| spec).collect()
    }

    /// Whether the corner columns and their pillars keep clear of the holes' standoffs, columns
    /// and what holds them.
    fn corner_columns_clear(&self) -> bool {
        let screw = self.screw_sizes();
        let holes = self.holes();
        let pillars = self.pillar_rects();
        for column in self.columns().iter().filter(|c| c.hole.is_none()) {
            let (x, y) = self.column_centre(column);
            let mut cover = vec![Rect::round(x, y, screw.column)];
            cover.extend(self.hold_boxes(&column.corner, column.hold).into_iter().map(|b| self.world_rect(&column.corner, b)));
            for hole in &holes {
                let (_, hole_cover) = self.hole_rects(hole);
                if cover.iter().any(|r| hole_cover.iter().any(|s| r.near(s, APART))) {
                    return false;
                }
            }
        }
        for hole in &holes {
            let (base, _) = self.hole_rects(hole);
            if pillars.iter().any(|(_, r)| r.near(&base, APART)) {
                return false;
            }
        }
        true
    }

    /// The refusal when no corner columns can be added: of the opening that took the last wall
    /// they could grow at, else of the holes.
    fn no_room_for_corner_columns(&self, openings: &[Opening]) -> Refusal {
        for k in 1..=openings.len() {
            if self.with_corner_columns(&self.opened(&openings[..k])).is_some() {
                continue;
            }
            let o = &openings[k - 1];
            let others: Vec<&str> = WALLS
                .iter()
                .filter(|(_, wall)| *wall != o.wall)
                .filter(|(w, _)| {
                    let mut opened = self.opened(&openings[..k - 1]);
                    opened[*w] = true;
                    self.with_corner_columns(&opened).is_some()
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

    /// What a presser and ledge on an end wall must keep clear of, as spans along it from the
    /// board's corner, with the opening each is for (none for the case's own parts).
    fn support_blocked(&self, wall: usize, openings: &[Opening]) -> Vec<(f64, f64, Option<u32>)> {
        let mut blocked = self.opening_blocks(wall, openings);
        blocked.extend(self.part_blocks(wall));
        blocked
    }

    /// What the openings take from a presser and ledge on an end wall.
    fn opening_blocks(&self, wall: usize, openings: &[Opening]) -> Vec<(f64, f64, Option<u32>)> {
        let mut blocked = Vec::new();
        let named = if wall == LEFT { Wall::Left } else { Wall::Right };
        for o in openings {
            let [u0, u1, ..] = o.extent();
            if o.wall == named {
                blocked.push((u0 - SUPPORT_CLEAR, u1 + SUPPORT_CLEAR, Some(o.number)));
            }
        }
        blocked
    }

    /// What of the case's own parts a presser and ledge on an end wall must keep clear of.
    fn part_blocks(&self, wall: usize) -> Vec<(f64, f64, Option<u32>)> {
        let strip = self.support_rect(wall, 0.0, self.support_reach_at(wall));
        let (_, by) = self.board_corner();
        let mut blocked = Vec::new();
        let mut parts: Vec<Rect> = self.pillar_rects().into_iter().map(|(_, r)| r).collect();
        parts.extend(self.hold_rects());
        let screw = self.screw_sizes();
        for column in self.columns() {
            let (x, y) = self.column_centre(&column);
            parts.push(Rect::round(x, y, screw.column));
        }
        for hole in self.holes() {
            let (x, y) = self.hole_centre(&hole);
            parts.push(Rect::round(x, y, self.standoff_diameter()));
        }
        for r in parts {
            if hundredths(r.x0) < hundredths(strip.x1 + APART) && hundredths(strip.x0 - APART) < hundredths(r.x1) {
                blocked.push((r.y0 - by - APART, r.y1 - by + APART, None));
            }
        }
        blocked
    }

    /// The centres of the pressers and ledges on an end wall, each as near its nominal place as
    /// it can stand; none when one cannot stand.
    fn place_supports(&self, wall: usize, openings: &[Opening]) -> Option<Vec<f64>> {
        let blocked: Vec<(f64, f64)> = self.support_blocked(wall, openings).into_iter().map(|(a, b, _)| (a, b)).collect();
        self.place_among(&blocked)
    }

    /// The centres as `place_supports` finds them, among spans already known to be blocked.
    fn place_among(&self, blocked: &[(f64, f64)]) -> Option<Vec<f64>> {
        let h = SUPPORT_WIDTH / 2.0;
        let (lo, hi) = self.support_bounds();
        let mut blocked = blocked.to_vec();
        let mut placed = Vec::new();
        for nominal in self.support_nominal() {
            let spans = free_centres(lo, hi, h, &blocked);
            let best = spans
                .iter()
                .map(|&(s0, s1)| nominal.clamp(s0, s1))
                .min_by(|a, b| (a - nominal).abs().partial_cmp(&(b - nominal).abs()).expect("numbers"))?;
            blocked.push((best - h - APART, best + h + APART));
            placed.push(rounded(best));
        }
        placed.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
        Some(placed)
    }

    /// The case with its pressers and ledges; none when one finds no room.
    fn supports_placed(&self, openings: &[Opening]) -> Option<CaseSpec> {
        let mut spec = *self;
        for (side, wall) in [(0, LEFT), (1, RIGHT)] {
            for (i, u) in self.place_supports(wall, openings)?.into_iter().enumerate() {
                spec.layout.supports[side][i] = Some(u);
            }
        }
        Some(spec)
    }

    /// The refusal when a presser and ledge find no room on an end wall: of the opening that
    /// took it, with where it could go instead; else of the holes.
    fn no_room_for_supports(&self, blamed: Option<&Opening>, wall: usize, openings: &[Opening]) -> Refusal {
        let named = if wall == LEFT { Wall::Left } else { Wall::Right };
        let (lo, hi) = self.support_bounds();
        let h = SUPPORT_WIDTH / 2.0;
        let Some(o) = blamed else {
            return Refusal {
                field: field::HOLE_LIST_KEY,
                message: format!(
                    "The board's holes and the corner columns leave no room on {} for the presser and ledge that hold the board at that end ({} mm wide, from {} to {} mm along it): use holes further from that end.",
                    named.phrase(),
                    shown(SUPPORT_WIDTH),
                    shown(lo - h),
                    shown(hi + h)
                ),
            };
        };
        // where the opening may go on its own wall and leave the pressers room (the filter
        // works for a case that has them; this one is still being laid out)
        let with_supports = CaseSpec { layout: Layout { supports: [[Some(0.0), None], [None, None]], ..self.layout }, ..*self };
        let spans = with_supports.wall_places(o, openings);
        let fit = if spans.is_empty() { "move another opening on that wall first".to_string() } else { format!("use a {} of {}", POSITION.title.to_lowercase(), spans_text(&spans)) };
        Refusal {
            field: POSITION.key,
            message: format!(
                "{} leaves no room on {} for the presser and ledge that hold the board at that end ({} mm wide, {} mm clear of openings, from {} to {} mm along it): {fit}.",
                o.label(),
                named.phrase(),
                shown(SUPPORT_WIDTH),
                shown(SUPPORT_CLEAR),
                shown(lo - h),
                shown(hi + h)
            ),
        }
    }

    /// Of these spans of positions (or of places across the Top, with `across`), the ones where
    /// the opening leaves the pressers and ledges room, the other openings kept. All of them
    /// for a case without pressers.
    pub(crate) fn support_filter(&self, o: &Opening, openings: &[Opening], spans: &[(f64, f64)], across: bool) -> Vec<(f64, f64)> {
        let walls: &[usize] = match o.wall {
            _ if self.supports().is_empty() => return spans.to_vec(),
            Wall::Left => &[LEFT],
            Wall::Right => &[RIGHT],
            _ => return spans.to_vec(),
        };
        let others: Vec<Opening> = openings.iter().filter(|p| p.number != o.number).copied().collect();
        let rest: Vec<Vec<(f64, f64)>> =
            walls.iter().map(|&w| self.support_blocked(w, &others).into_iter().map(|(a, b, _)| (a, b)).collect()).collect();
        let mut kept: Vec<(f64, f64)> = Vec::new();
        for &(from, to) in spans {
            let mut at = from;
            while at <= to + 1e-9 {
                let moved = if across { Opening { across: at, ..*o } } else { Opening { position: at, ..*o } };
                let fits = walls.iter().zip(&rest).all(|(&w, rest)| {
                    let mut blocked = rest.clone();
                    blocked.extend(self.opening_blocks(w, &[moved]).into_iter().map(|(a, b, _)| (a, b)));
                    self.place_among(&blocked).is_some()
                });
                if fits {
                    match kept.last_mut() {
                        Some(last) if hundredths(at - last.1) <= 1 => last.1 = at,
                        _ => kept.push((at, at)),
                    }
                }
                at = rounded(at + 0.01);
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
            let grown: Vec<&str> = WALLS.iter().filter(|(w, _)| self.layout.grow[*w] > 0.0).map(|(_, wall)| wall.name()).collect();
            let why = match (self.kind, holes.is_empty()) {
                (HoleKind::None, _) | (_, true) => "the board has no holes".to_string(),
                _ => format!(
                    "the board's holes give no two columns {} mm or more apart along it",
                    shown(self.board_length() / 2.0)
                ),
            };
            notes.push(format!(
                "The cover is held by {} in the case's {} {}, with {screw} screws from below through the base's corners, since {why}. For {}, the case is {} mm larger at the {} {}.",
                if corners.len() == 1 { "a column" } else { "columns" },
                crate::opening::and_list(&corners.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                if corners.len() == 1 { "corner" } else { "corners" },
                if corners.len() == 1 { "it" } else { "them" },
                shown(self.layout.grow.iter().cloned().fold(0.0, f64::max)),
                crate::opening::and_list(&grown.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                if grown.len() == 1 { "wall" } else { "walls" }
            ));
        }
        let supports = self.supports();
        if !supports.is_empty() {
            let nominal = self.support_nominal();
            let mut where_: Vec<String> = Vec::new();
            for (side, name) in [(0, "Left"), (1, "Right")] {
                let at: Vec<String> = self.layout.supports[side].iter().flatten().map(|u| shown(*u)).collect();
                where_.push(format!("on the {name} wall at {} mm", crate::opening::and_list(&at)));
            }
            notes.push(format!(
                "The board is held by fewer than two screws: it rests on {n} ledges and is held down by {n} pressers that come to {} mm above it, {} from the board's corner.",
                shown(crate::case::FOOT_GAP),
                where_.join(" and "),
                n = supports.len()
            ));
            let moved: Vec<String> = supports
                .iter()
                .filter(|(_, u)| !nominal.iter().any(|n| hundredths(*n) == hundredths(*u)))
                .map(|(w, u)| format!("{} mm on the {} wall", shown(*u), if *w == LEFT { "Left" } else { "Right" }))
                .collect();
            if !moved.is_empty() {
                notes.push(format!(
                    "Pressers and ledges were moved from their places ({} mm from the board's corners) to keep clear of openings, columns or standoffs: {}.",
                    shown(nominal[0]),
                    crate::opening::and_list(&moved)
                ));
            }
        }
        notes
    }
}

#[cfg(test)]
mod tests {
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
    fn an_opening_that_leaves_a_presser_no_room_is_refused_with_where_it_fits() {
        // a narrow board: one presser in the middle of each end; an opening as wide as the end
        let spec = no_holes(30.0, 12.0).settled().unwrap();
        let wide = opening(1, Wall::Right, 6.0, 12.0);
        let refusal = spec.arranged(&[wide]).unwrap_err();
        assert_eq!(refusal.field, "position");
        assert!(refusal.message.starts_with("Opening 1 on the Right wall leaves no room on the Right wall for the presser and ledge"), "{}", refusal.message);
        let narrow = opening(1, Wall::Right, 6.0, 4.0);
        assert!(spec.arranged(&[narrow]).is_ok());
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
}
