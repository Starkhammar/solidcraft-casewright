//! Openings in a case's walls and top: what a person asks for, how each is cut, which are
//! merged, and every refusal with its message.
//!
//! The walls are named from the board: with the board's first corner (the one the holes are
//! measured from) nearest you and its length running to the right, FRONT is the long wall at
//! that corner, BACK the long wall opposite, LEFT the short wall at that corner, RIGHT the short
//! wall at the far end, TOP the cover's top. In the design: Front faces -Y, Back +Y, Left -X,
//! Right +X.
//!
//! A place on a wall is `u` along it, measured from the board's first corner (along the board's
//! length on Front and Back, across its width on Left and Right), and `v` above the board's top
//! surface, which is where base and cover meet. On the Top, `u` runs along the length and `v`
//! across the width, both from the board's first corner.

use crate::case::{CaseSpec, Corner, Hold, Rect, BACK, FOOT_GAP, FRONT, GROOVE_DEPTH, LEFT, LIP_HEIGHT, REACH, RIGHT};
use crate::field::{field, range_text, Field};
use crate::{hundredths, rounded, shown, step_down, step_up, Refusal};
use std::f64::consts::PI;

/// The wall a closed hole needs under it, from the split up: the groove (1.8) and 2.2 mm of
/// whole wall above it. An opening that starts lower is a notch, open at the cover's lower edge.
/// A judgement (the plan's ruling 9), not a limit of SolidCraft, which cuts a hole anywhere.
pub const UNDER_A_HOLE: f64 = 4.0;
/// Two notches with a leg of wall narrower than this between them are merged into one: in the
/// trial case a leg 1.8 wide hung 5 mm long, and legs 3.0 and 3.5 wide hung 14 to 16.5 long.
pub const NARROWEST_LEG: f64 = 4.0;
/// The narrowest leg of wall left at a corner, measured to the outside of the adjoining wall.
pub const CORNER_LEG: f64 = 3.0;
/// The least wall between an opening and the underside of the cover's top, and between two
/// closed holes: three lines of a 0.4 mm nozzle.
pub const STRIP: f64 = 1.2;
/// The least wall between a notch and the underside of the cover's top. Across a notch the wall
/// hangs from this strip and the top alone; the trial case's widest notch (52.5 mm) had 1.5
/// under a 2 mm top. A judgement from that build, not a limit of SolidCraft, which built
/// narrower strips without complaint: refused, not warned, since what it would print is a
/// lintel too thin to carry the wall's ends.
pub const NOTCH_STRIP: f64 = 1.5;
/// The most openings a case takes: each costs up to 6 commands, and a run may make 200.
pub const MOST: usize = 20;

/// Vents: a row of rectangular slots on the Top or a wall, each `VENT_SLOT` wide with
/// `VENT_GAP` of wall or top between them (at least the 1.2 mm strip a printed wall needs), as
/// long as the room allows up to `VENT_LONGEST`; on a wall their lower edge `VENT_ABOVE` over
/// the board, above the notch's limit, so that each is a closed slot. They are numbered from
/// `VENT_FROM` among the openings, which keeps them clear of columns, webs, pressers, pads and
/// the lip by the openings' own rules; at most `MOST_SLOTS`, and two for each opening fewer than
/// `MOST` (a slot is one box cut: host calls stay within the case's budget).
pub const VENT_FROM: u32 = 1001;
pub const VENT_SLOT: f64 = 2.0;
pub const VENT_GAP: f64 = 2.0;
pub const VENT_LONGEST: f64 = 30.0;
pub const VENT_ABOVE: f64 = 4.5;
pub const VENT_EDGE: f64 = 3.0;
pub const MOST_SLOTS: usize = 12;
/// Fewer slots than this are no vents: the place is not offered.
pub const LEAST_SLOTS: usize = 3;
pub const VENTS_KEY: &str = "vents";
pub const VENTS_TITLE: &str = "Vents";
pub const NO_VENTS: &str = "none";
/// How far a cut starts outside the wall, and how far it goes past the wall's inside. The inner
/// overshoot is less than the smallest gap between a screw column and the wall (the joint gap,
/// 0.1 at the least).
const OUTSIDE: f64 = 0.5;
const INSIDE: f64 = 0.05;
/// How close a standoff must be to the wall for a cut to touch it.
const TOUCHING: f64 = 0.1;
/// How far a cut stays from the edges it may come up to: a wall's inside corner, a block or web,
/// a standoff. A cutter that met such an edge exactly failed in SolidCraft's kernel (the review:
/// a round opening 2.05 wide at 1.02 on the Right wall, its edge at the corner's limit, "Face
/// has Coincident Edges"; 1.03 built).
pub const EDGE_CLEAR: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wall {
    Front,
    Back,
    Left,
    Right,
    Top,
}

impl Wall {
    pub const ALL: [Wall; 5] = [Wall::Front, Wall::Back, Wall::Left, Wall::Right, Wall::Top];

    pub fn name(&self) -> &'static str {
        match self {
            Wall::Front => "Front",
            Wall::Back => "Back",
            Wall::Left => "Left",
            Wall::Right => "Right",
            Wall::Top => "Top",
        }
    }

    pub fn from_name(name: &str) -> Option<Wall> {
        Wall::ALL.into_iter().find(|wall| wall.name() == name)
    }

    /// As a sentence names it: "the Front wall", "the Top".
    pub fn phrase(&self) -> String {
        match self {
            Wall::Top => "the Top".into(),
            wall => format!("the {} wall", wall.name()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rounded,
    Rectangle,
    Round,
    Slot,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Rounded, Shape::Rectangle, Shape::Round, Shape::Slot];

    pub fn name(&self) -> &'static str {
        match self {
            Shape::Rounded => "rounded rectangle",
            Shape::Rectangle => "rectangle",
            Shape::Round => "round",
            Shape::Slot => "slot",
        }
    }

    pub fn from_name(name: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|shape| shape.name() == name)
    }
}

pub const WIDTH: Field = field(0, "width", "Width", 1.0, 390.0, 12.0);
pub const HEIGHT: Field = field(1, "height", "Height", 1.0, 300.0, 6.0);
pub const POSITION: Field = field(2, "position", "Position along the wall", -10.0, 410.0, 20.0);
pub const ACROSS: Field = field(3, "across", "Position across the top", -10.0, 410.0, 20.0);
pub const ABOVE: Field = field(4, "above", "Lower edge above the board", -55.0, 300.0, 0.0);
pub const ROUNDING: Field = field(5, "rounding", "Corner rounding", 0.0, 50.0, 1.0);
/// The number fields of Add Opening, in the dialog's order.
pub const OPENING_FIELDS: [Field; 6] = [WIDTH, HEIGHT, POSITION, ACROSS, ABOVE, ROUNDING];

/// An opening as asked for. `number` is what a person refers to it by; it is given once and
/// never again in its case. For a round opening `width` is the diameter. On the Top, `position`
/// is along the board's length and `across` across its width; on a wall `across` is not used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    pub number: u32,
    pub wall: Wall,
    pub shape: Shape,
    pub width: f64,
    pub height: f64,
    pub position: f64,
    pub across: f64,
    pub above: f64,
    pub rounding: f64,
}

impl Default for Opening {
    fn default() -> Self {
        Opening {
            number: 1,
            wall: Wall::Front,
            shape: Shape::Rounded,
            width: WIDTH.default,
            height: HEIGHT.default,
            position: POSITION.default,
            across: ACROSS.default,
            above: ABOVE.default,
            rounding: ROUNDING.default,
        }
    }
}

impl Opening {
    /// The width's title in a message: a round opening's width is its diameter.
    pub fn width_title(&self) -> String {
        if self.shape == Shape::Round {
            format!("{} (diameter)", WIDTH.title)
        } else {
            WIDTH.title.into()
        }
    }

    /// "Opening 3 on the Front wall".
    pub fn label(&self) -> String {
        format!("Opening {} on {}", self.number, self.wall.phrase())
    }

    /// The opening as it is kept: every length rounded to 0.01 mm, each field that counts for
    /// its shape and wall within its range, and what does not count set to what follows (a
    /// round opening is as high as wide; a rectangle has no rounding).
    pub fn settled(&self) -> Result<Opening, Refusal> {
        let mut o = *self;
        for value in [&mut o.width, &mut o.height, &mut o.position, &mut o.across, &mut o.above, &mut o.rounding] {
            *value = rounded(*value);
        }
        WIDTH.check(o.width)?;
        if o.shape == Shape::Round {
            o.height = o.width;
        } else {
            HEIGHT.check(o.height)?;
        }
        POSITION.check(o.position)?;
        if o.wall == Wall::Top {
            ACROSS.check(o.across)?;
            o.above = 0.0;
        } else {
            ABOVE.check(o.above)?;
            o.across = 0.0;
        }
        let half = rounded(o.width.min(o.height) / 2.0);
        match o.shape {
            Shape::Rectangle => o.rounding = 0.0,
            Shape::Round | Shape::Slot => o.rounding = half,
            Shape::Rounded => {
                ROUNDING.check(o.rounding)?;
                if hundredths(o.rounding) > hundredths(half) {
                    return Err(ROUNDING.refuse(
                        o.rounding,
                        &format!("too large for an opening {} x {} mm", shown(o.width), shown(o.height)),
                        &range_text(0.0, half),
                    ));
                }
            }
        }
        Ok(o)
    }

    /// The opening's extent: `u` from, to and `v` from, to.
    pub fn extent(&self) -> [f64; 4] {
        let (u0, u1) = (self.position - self.width / 2.0, self.position + self.width / 2.0);
        let extent = if self.wall == Wall::Top {
            [u0, u1, self.across - self.height / 2.0, self.across + self.height / 2.0]
        } else {
            [u0, u1, self.above, self.above + self.height]
        };
        extent.map(rounded)
    }
}

/// The body a cut is made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Base,
    Cover,
}

/// The form of a cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// Open at the split: in the cover from its lower edge up to `v1`, its two upper corners
    /// rounded with `round`; in the base from the rim (through the lip) down to `v0`, square.
    Notch { round: f64 },
    /// Closed all round, its four corners rounded with `radius` (0: a rectangle; half the
    /// shorter side: a slot, or a circle).
    Hole { radius: f64 },
}

/// One cut through a wall or the top: its extent in `u` and `v` and its form.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub part: Part,
    pub wall: Wall,
    /// The numbers of the openings it is cut for, ascending.
    pub openings: Vec<u32>,
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    pub form: Form,
}

/// A solid that is cut out of a body, in the design's millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tool {
    Box {
        min: [f64; 3],
        max: [f64; 3],
    },
    /// A cylinder from `base` along +`axis` ('X', 'Y' or 'Z').
    Cylinder {
        axis: char,
        base: [f64; 3],
        diameter: f64,
        length: f64,
    },
}

/// How one opening comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    Hole,
    NotchInCover,
    NotchInBaseAndCover,
    /// A notch in the cover from the split, with the base's lip taken away under it: the
    /// opening's lower edge is above the split but under the lip's top.
    NotchInCoverAndLip,
    NotchInBase,
    TopHole,
}

impl Made {
    pub fn name(&self) -> &'static str {
        match self {
            Made::Hole => "hole in the cover",
            Made::NotchInCover => "notch in the cover",
            Made::NotchInBaseAndCover => "notch in base and cover",
            Made::NotchInCoverAndLip => "notch in the cover and the base's lip",
            Made::NotchInBase => "notch in the base",
            Made::TopHole => "hole in the top",
        }
    }
}

/// Everything the openings of a case come to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub cuts: Vec<Cut>,
    /// How each opening comes out, by number, in the order given.
    pub made: Vec<(u32, Made)>,
    /// The groups of openings cut as one, each with its wall.
    pub merged: Vec<(Wall, Vec<u32>)>,
    /// What the person should know.
    pub notes: Vec<String>,
    /// What the cuts take from each body, in mm³.
    pub base_removed: f64,
    pub cover_removed: f64,
}

/// A wall as the rules see it.
struct Facts {
    /// The least and the most `u` an opening may reach.
    u_min: f64,
    u_max: f64,
    /// Where a corner block or web joins this wall: from, to, and what it is.
    holds: Vec<(f64, f64, &'static str)>,
    /// The standoffs and corner pillars that touch this wall: from, to, and what it is.
    standoffs: Vec<(f64, f64, &'static str)>,
    /// The screw columns by this wall: from, to, and how far behind the wall's inside.
    columns: Vec<(f64, f64, f64)>,
}

/// A group of openings on one wall while they are merged.
#[derive(Debug, Clone)]
struct Group {
    numbers: Vec<u32>,
    notch: bool,
    u0: f64,
    u1: f64,
    v0: f64,
    v1: f64,
    /// The rounding of the group's tallest member.
    round: f64,
}

fn list(numbers: &[u32]) -> String {
    let names: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Names as a sentence lists them: "a", "a and b", "a, b and c".
pub(crate) fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Choices as a sentence offers them: "a", "a or b", "a, b or c".
pub(crate) fn or_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

fn overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> bool {
    hundredths(a0) < hundredths(b1) && hundredths(b0) < hundredths(a1)
}

/// The area of a rectangle with four corners rounded.
fn rounded_rectangle(width: f64, height: f64, radius: f64) -> f64 {
    width * height - (4.0 - PI) * radius * radius
}

/// The centres along a wall an opening may have: from `lo` to `hi` less, for each span in
/// `clear_of`, the centres that would bring it within `EDGE_CLEAR` of that span. `fits` tells
/// whether a centre is taken as the rules take it (the extent rounded to 0.01 mm); each end is
/// on the 0.01 step and moved inwards until it fits.
fn free_spans(lo: f64, hi: f64, half: f64, clear_of: &[(f64, f64)], fits: impl Fn(f64) -> bool) -> Vec<(f64, f64)> {
    let mut spans = vec![(step_up(lo), step_down(hi))];
    for &(a0, a1) in clear_of {
        let (below, above) = (step_down(a0 - EDGE_CLEAR - half), step_up(a1 + EDGE_CLEAR + half));
        spans = spans
            .into_iter()
            .flat_map(|(s0, s1)| {
                let mut kept = Vec::new();
                if s0 < below.min(s1) + 1e-9 {
                    kept.push((s0, below.min(s1)));
                }
                if above.max(s0) < s1 + 1e-9 {
                    kept.push((above.max(s0), s1));
                }
                kept
            })
            .collect();
    }
    let mut out = Vec::new();
    for (mut s0, mut s1) in spans {
        for _ in 0..3 {
            if s0 <= s1 && !fits(s0) {
                s0 = rounded(s0 + 0.01);
            }
            if s0 <= s1 && !fits(s1) {
                s1 = rounded(s1 - 0.01);
            }
        }
        if s0 <= s1 + 1e-9 && fits(s0) && fits(s1) {
            out.push((s0, s1));
        }
    }
    out
}

/// Spans as a suggestion names them: "5 to 20 mm, or 30 to 80 mm".
fn spans_text(spans: &[(f64, f64)]) -> String {
    let parts: Vec<String> = spans.iter().map(|&(a, b)| range_text(a, b)).collect();
    parts.join(", or ")
}

/// A straight part shorter than this between two rounds is left out, the rounds made to meet:
/// a round opening whose extent came out 12.44 x 12.46 after rounding to 0.01 was cut as two
/// discs 0.02 apart with a sliver of box between, and SolidCraft's kernel failed on it (the
/// review's Top opening, round 12.45; "no vertex use at an end of the edge", and at another
/// place "faces that bound no material").
const SNAP: f64 = 0.05;

/// The rounding a shape `w` x `h` is cut with, asked `radius` (on the upper corners only, or on
/// all four with `all`): the radius, and whether the round takes the whole width and the whole
/// height. Where the straight part between two rounds would be under `SNAP`, the round takes it.
fn rounding(w: f64, h: f64, radius: f64, all: bool) -> (f64, bool, bool) {
    let r = radius.min(w / 2.0).min(if all { h / 2.0 } else { h });
    if hundredths(r) <= 0 {
        return (0.0, false, false);
    }
    let wide = 2.0 * r >= w - SNAP;
    let tall = all && 2.0 * r >= h - SNAP;
    match (wide, tall) {
        (true, true) => (w.min(h) / 2.0, true, true),
        (true, false) => (w / 2.0, true, false),
        (false, true) => (h / 2.0, false, true),
        _ => (r, false, false),
    }
}

/// The area of a shape as `pieces` cuts it, all four corners rounded.
fn hole_area(w: f64, h: f64, radius: f64) -> f64 {
    match rounding(w, h, radius, true) {
        (r, true, true) => PI * r * r,
        (r, ..) => rounded_rectangle(w, h, r),
    }
}

/// The flat pieces a shape is cut as: rectangles `[u0, u1, v0, v1]` and discs `[u, v, radius]`.
/// The shape is the rectangle with its two upper corners rounded with `radius`, and its two
/// lower ones as well when `all` is set.
fn pieces(u0: f64, u1: f64, v0: f64, v1: f64, radius: f64, all: bool) -> (Vec<[f64; 4]>, Vec<[f64; 3]>) {
    let (r, wide, tall) = rounding(u1 - u0, v1 - v0, radius, all);
    if hundredths(r) <= 0 {
        return (vec![[u0, u1, v0, v1]], Vec::new());
    }
    if wide && tall {
        // round: one disc
        return (Vec::new(), vec![[(u0 + u1) / 2.0, (v0 + v1) / 2.0, r]]);
    }
    let low = if all { v0 + r } else { v0 };
    let mut rects = Vec::new();
    let mut discs = Vec::new();
    // the middle, full width, between the rounded ends
    if !tall && hundredths(v1 - r) > hundredths(low) {
        rects.push([u0, u1, low, v1 - r]);
    }
    if tall && !wide {
        // a lying slot: one rectangle between two discs
        rects.push([u0 + r, u1 - r, v0, v1]);
        discs.extend([[u0 + r, v0 + r, r], [u1 - r, v0 + r, r]]);
        return (rects, discs);
    }
    if wide {
        discs.push([(u0 + u1) / 2.0, v1 - r, r]);
        if all && !tall {
            discs.push([(u0 + u1) / 2.0, v0 + r, r]);
        }
    } else {
        // between the corners: one rectangle over the whole height when all four are round
        rects.push([u0 + r, u1 - r, if all { v0 } else { v1 - r }, v1]);
        discs.extend([[u0 + r, v1 - r, r], [u1 - r, v1 - r, r]]);
        if all {
            discs.extend([[u0 + r, v0 + r, r], [u1 - r, v0 + r, r]]);
        }
    }
    (rects, discs)
}

impl CaseSpec {
    /// The board's size along a wall's `u`.
    fn wall_span(&self, wall: Wall) -> f64 {
        match wall {
            Wall::Front | Wall::Back | Wall::Top => self.board_length(),
            Wall::Left | Wall::Right => self.board_width(),
        }
    }

    /// How far inside the adjoining wall's inside face an opening must stay: the corner leg
    /// (measured to that wall's outside) and the round of the inside corner.
    fn corner_margin(&self) -> f64 {
        (CORNER_LEG - self.wall()).max(self.inside_corner_radius()).max(0.0)
    }

    /// The positions along its wall where a single opening, as it is, keeps its corner legs and
    /// cuts no block, web or standoff in its way (`group_fits`).
    /// The positions along its wall where a single opening, as it is, may go on its own: on the
    /// wall between its corner legs and clear of the blocks, webs and standoffs there. For the
    /// Top, between the walls along the length.
    pub(crate) fn wall_places(&self, o: &Opening, openings: &[Opening]) -> Vec<(f64, f64)> {
        if o.wall == Wall::Top {
            let margin = self.inside_corner_radius().max(STRIP);
            let half = o.width / 2.0;
            let lo = step_up(-self.margin(LEFT) + margin + EDGE_CLEAR + half);
            let hi = step_down(self.board_length() + self.margin(RIGHT) - margin - EDGE_CLEAR - half);
            let spans = if lo <= hi { vec![(lo, hi)] } else { Vec::new() };
            return self.support_filter(o, openings, &spans, false);
        }
        self.places(o, &self.facts(o.wall), openings)
    }

    fn places(&self, o: &Opening, facts: &Facts, openings: &[Opening]) -> Vec<(f64, f64)> {
        // only a refusal asks, and its places are not wanted (`budget::plainly`)
        if crate::budget::plain() {
            return Vec::new();
        }
        let [_, _, v0, v1] = o.extent();
        let half = o.width / 2.0;
        let mut clear_of: Vec<(f64, f64)> = Vec::new();
        if hundredths(v1) > hundredths(GROOVE_DEPTH) {
            clear_of.extend(facts.holds.iter().map(|&(a0, a1, _)| (a0, a1)));
        }
        clear_of.extend(facts.standoffs.iter().filter(|&&(.., kind)| hundredths(v0) < hundredths(self.standoff_top(kind))).map(|&(a0, a1, _)| (a0, a1)));
        let fits = |position: f64| {
            let [u0, u1, ..] = Opening { position, ..*o }.extent();
            hundredths(u0) >= hundredths(facts.u_min)
                && hundredths(u1) <= hundredths(facts.u_max)
                && clear_of.iter().all(|&(a0, a1)| !overlap(u0, u1, a0 - EDGE_CLEAR, a1 + EDGE_CLEAR))
        };
        let spans = free_spans(facts.u_min + half, facts.u_max - half, half, &clear_of, fits);
        self.support_filter(o, openings, &spans, false)
    }

    /// Where a lone opening fits on its wall before the pressers are asked (`places` without
    /// `support_filter`): for the vents, which keep clear of the pressers as they stand.
    fn bare_places(&self, o: &Opening) -> Vec<(f64, f64)> {
        let facts = self.facts(o.wall);
        let [_, _, v0, v1] = o.extent();
        let half = o.width / 2.0;
        let mut clear_of: Vec<(f64, f64)> = Vec::new();
        if hundredths(v1) > hundredths(GROOVE_DEPTH) {
            clear_of.extend(facts.holds.iter().map(|&(a0, a1, _)| (a0, a1)));
        }
        clear_of.extend(facts.standoffs.iter().filter(|&&(.., kind)| hundredths(v0) < hundredths(self.standoff_top(kind))).map(|&(a0, a1, _)| (a0, a1)));
        let fits = |position: f64| {
            let [u0, u1, ..] = Opening { position, ..*o }.extent();
            hundredths(u0) >= hundredths(facts.u_min)
                && hundredths(u1) <= hundredths(facts.u_max)
                && clear_of.iter().all(|&(a0, a1)| !overlap(u0, u1, a0 - EDGE_CLEAR, a1 + EDGE_CLEAR))
        };
        free_spans(facts.u_min + half, facts.u_max - half, half, &clear_of, fits)
    }

    /// From the wall's inside to the board's edge at the near and the far end of `u`.
    fn end_margins(&self, wall: Wall) -> (f64, f64) {
        match wall {
            Wall::Front | Wall::Back | Wall::Top => (self.margin(LEFT), self.margin(RIGHT)),
            Wall::Left | Wall::Right => (self.margin(FRONT), self.margin(BACK)),
        }
    }

    fn facts(&self, wall: Wall) -> Facts {
        let span = self.wall_span(wall);
        let (near_margin, far_margin) = self.end_margins(wall);
        let screw = self.screw_sizes();
        let mut facts = Facts {
            u_min: rounded(-near_margin + self.corner_margin() + EDGE_CLEAR),
            u_max: rounded(span + far_margin - self.corner_margin() - EDGE_CLEAR),
            holds: Vec::new(),
            standoffs: Vec::new(),
            columns: Vec::new(),
        };
        // is a place in this corner frame on the wall, and at its far end? Its distance along
        // the wall from the adjoining wall's inside, and from this wall's inside.
        let on_wall = |corner: &Corner| -> Option<(bool, f64, f64)> {
            match wall {
                Wall::Front => (!corner.far_across).then_some((corner.far_along, corner.along, corner.across)),
                Wall::Back => corner.far_across.then_some((corner.far_along, corner.along, corner.across)),
                Wall::Left => (!corner.far_along).then_some((corner.far_across, corner.across, corner.along)),
                Wall::Right => corner.far_along.then_some((corner.far_across, corner.across, corner.along)),
                Wall::Top => None,
            }
        };
        // a distance from the adjoining wall's inside, as `u`
        let range = |far: bool, t0: f64, t1: f64| {
            let at = |t: f64| if far { span + far_margin - t } else { t - near_margin };
            (at(t0).min(at(t1)), at(t0).max(at(t1)))
        };
        for column in self.columns() {
            let corner = column.corner;
            let Some((far, along, behind)) = on_wall(&corner) else { continue };
            let kind = match column.hold {
                Hold::CornerBlock => "corner block",
                _ => "web",
            };
            for [a0, a1, b0, b1] in self.hold_boxes(&corner, column.hold) {
                // the box's extent along this wall, and whether it reaches this wall
                let (t0, t1, from_wall) = if matches!(wall, Wall::Front | Wall::Back) { (a0, a1, b0) } else { (b0, b1, a0) };
                if from_wall == 0.0 {
                    let (u0, u1) = range(far, t0, t1);
                    facts.holds.push((u0, u1, kind));
                }
            }
            let (u0, u1) = range(far, along - screw.column / 2.0, along + screw.column / 2.0);
            facts.columns.push((u0, u1, behind - screw.column / 2.0));
        }
        let standoff = self.standoff_diameter();
        for hole in self.holes() {
            let Some((far, along, behind)) = on_wall(&hole.corner) else { continue };
            if behind - standoff / 2.0 < TOUCHING {
                let (u0, u1) = range(far, along - standoff / 2.0, along + standoff / 2.0);
                facts.standoffs.push((u0, u1, "standoff"));
            }
        }
        // the pillars under the corner columns stand in the corner, against both walls
        for index in (0..4).filter(|&i| self.layout.corner_columns[i]) {
            let (_, p) = self.corner_column_place();
            let corner = Corner { along: p, across: p, ..self.corner_column(index) };
            if let Some((far, ..)) = on_wall(&corner) {
                let (u0, u1) = range(far, 0.0, p);
                facts.standoffs.push((u0, u1, "corner pillar"));
            }
        }
        facts
    }

    /// The wall a picked point lies on: the outside face it is nearest. None for a point on
    /// the underside or the floor inside.
    pub fn wall_at(&self, point: [f64; 3]) -> Option<Wall> {
        let place = self.footprint();
        let [x, y, z] = point;
        let faces = [
            (Some(Wall::Front), (y - place.y0).abs()),
            (Some(Wall::Back), (y - place.y1).abs()),
            (Some(Wall::Left), (x - place.x0).abs()),
            (Some(Wall::Right), (x - place.x1).abs()),
            (Some(Wall::Top), (z - self.outside_height()).abs()),
            // the underside, or the floor's upper side inside
            (None, if z <= self.floor() + 1e-6 { z.abs().min((self.floor() - z).abs()) } else { z.abs() }),
        ];
        // the first of equals: a point on an upright edge is taken for the long wall
        let mut nearest = faces[0];
        for face in faces {
            if face.1 < nearest.1 - 1e-9 {
                nearest = face;
            }
        }
        nearest.0
    }

    /// The vents' slots on `wall` (laid out case, the person's openings given), at most `cap`:
    /// from the middle of the board's span outwards, each where it fits on its own with no
    /// column behind it, and a strip and more from the person's openings on that wall.
    pub fn vent_slots(&self, wall: Wall, openings: &[Opening], cap: usize) -> Vec<Opening> {
        let boxes = self.cut_boxes(openings);
        self.vent_slots_among(wall, openings, &boxes, cap)
    }

    /// The person's openings as they are cut, by wall: each opening's box and each merged
    /// group's (a merged group is one box). One plan of the openings, for every wall.
    pub fn cut_boxes(&self, openings: &[Opening]) -> Vec<(Wall, [f64; 4])> {
        let mine: Vec<Opening> = openings.iter().filter(|o| o.number < VENT_FROM).copied().collect();
        let mut boxes: Vec<(Wall, [f64; 4])> = mine.iter().map(|o| (o.wall, o.extent())).collect();
        if let Ok(plan) = self.openings_plan(&mine) {
            for (wall, numbers) in &plan.merged {
                let members: Vec<[f64; 4]> = mine.iter().filter(|o| numbers.contains(&o.number)).map(Opening::extent).collect();
                if let Some(first) = members.first() {
                    boxes.push((*wall, members.iter().fold(*first, |b, e| [b[0].min(e[0]), b[1].max(e[1]), b[2].min(e[2]), b[3].max(e[3])])));
                }
            }
        }
        boxes
    }

    pub(crate) fn vent_slots_among(&self, wall: Wall, openings: &[Opening], boxes: &[(Wall, [f64; 4])], cap: usize) -> Vec<Opening> {
        let cap = cap.min(MOST_SLOTS).min(2 * MOST.saturating_sub(openings.iter().filter(|o| o.number < VENT_FROM).count()));
        let span = self.wall_span(wall);
        let proto = if wall == Wall::Top {
            let length = (self.board_width() - 2.0 * VENT_EDGE).min(VENT_LONGEST);
            if length < 6.0 {
                return Vec::new();
            }
            Opening { number: VENT_FROM, wall, shape: Shape::Rectangle, width: VENT_SLOT, height: rounded(length), position: 0.0, across: rounded(self.board_width() / 2.0), above: 0.0, rounding: 0.0 }
        } else {
            let high = (self.room_above() - NOTCH_STRIP - VENT_ABOVE - 0.5).min(15.0);
            if high < 4.0 {
                return Vec::new();
            }
            Opening { number: VENT_FROM, wall, shape: Shape::Rectangle, width: VENT_SLOT, height: rounded(high), position: 0.0, across: 0.0, above: VENT_ABOVE, rounding: 0.0 }
        };
        // where a slot may stand on its own: once for the row (the openings' own rules)
        let spans = if wall == Wall::Top { self.wall_places(&proto, &[]) } else { self.bare_places(&proto) };
        // the pressers on this wall as they stand: a slot keeps clear of each
        let pressers: Vec<f64> = self.supports().into_iter().filter(|(w, _)| crate::layout::WALLS.iter().any(|(k, named)| k == w && *named == wall)).map(|(_, u)| u).collect();
        let taken = if wall == Wall::Top { self.top_taken() } else { Vec::new() };
        // no slot with a screw column behind it
        let behind: Vec<(f64, f64)> = if wall == Wall::Top { Vec::new() } else { self.facts(wall).columns.iter().map(|&(a0, a1, _)| (a0, a1)).collect() };
        let pitch = VENT_SLOT + VENT_GAP;
        let middle = span / 2.0;
        let steps = (span / pitch).ceil() as i64 + 1;
        // a slot is kept a leg's width from the person's openings on a wall (what the merging
        // rule asks of a hole beside a notch, more than of two holes) and a strip on the Top
        let keep = if wall == Wall::Top { STRIP } else { NARROWEST_LEG };
        let boxes: Vec<[f64; 4]> = boxes.iter().filter(|(w, _)| *w == wall).map(|(_, b)| *b).collect();
        let mut found = Vec::new();
        for k in (0..=steps).flat_map(|k| if k == 0 { vec![0] } else { vec![k, -k] }) {
            if found.len() >= cap {
                break;
            }
            let u = rounded(middle + k as f64 * pitch);
            if u - VENT_SLOT / 2.0 < VENT_EDGE - 0.001 || u + VENT_SLOT / 2.0 > span - VENT_EDGE + 0.001 {
                continue;
            }
            if !spans.iter().any(|&(lo, hi)| hundredths(u) >= hundredths(lo) && hundredths(u) <= hundredths(hi)) {
                continue;
            }
            let slot = Opening { position: u, ..proto };
            let [a0, a1, b0, b1] = slot.extent();
            let apart = |[c0, c1, d0, d1]: [f64; 4], gap: f64| (c0.max(a0) - c1.min(a1)) >= gap - 1e-9 || (d0.max(b0) - d1.min(b1)) >= gap - 1e-9;
            let h = crate::case::SUPPORT_WIDTH / 2.0 + 0.02 + crate::layout::SUPPORT_CLEAR;
            if pressers.iter().any(|&c| overlap(a0, a1, c - h, c + h)) {
                continue;
            }
            if behind.iter().any(|&(c0, c1)| overlap(a0, a1, c0 - STRIP, c1 + STRIP)) {
                continue;
            }
            if !boxes.iter().all(|b| apart(*b, keep)) || !taken.iter().all(|t| apart(*t, EDGE_CLEAR + 0.01)) {
                continue;
            }
            found.push(slot);
        }
        found.sort_by(|a, b| a.position.partial_cmp(&b.position).expect("numbers"));
        for (i, o) in found.iter_mut().enumerate() {
            o.number = VENT_FROM + i as u32;
        }
        found
    }

    /// Whether an opening is the one Create Case made for a connector of the case's board.
    pub fn is_connector_opening(&self, o: &Opening) -> bool {
        let Some(board) = self.board else { return false };
        board.all_openings(self.board_thickness()).iter().any(|c| {
            c.wall == o.wall && hundredths(c.position) == hundredths(o.position) && hundredths(c.width) == hundredths(o.width) && hundredths(c.above) == hundredths(o.above)
        })
    }

    /// Whether an opening as it is has a place on its wall, on its own (`wall_places`).
    pub fn wall_fits(&self, o: &Opening, openings: &[Opening]) -> bool {
        if o.wall == Wall::Top {
            return !self.wall_places(o, openings).is_empty();
        }
        self.support_any(o, openings, &self.bare_places(o))
    }

    /// What the openings come to: the cuts, the merged groups and the notes, or the refusal of
    /// the first opening that does not fit. The openings are settled ones (`Opening::settled`).
    pub fn openings_plan(&self, openings: &[Opening]) -> Result<Plan, Refusal> {
        let own = openings.iter().filter(|o| o.number < VENT_FROM).count();
        if own > MOST {
            return Err(Refusal {
                field: "openings",
                message: format!("A case takes at most {MOST} openings; this would be number {own}: remove one first."),
            });
        }
        // nothing to cut, nothing to refuse (the walls' facts are dear in the dialog hook's fuel)
        if openings.is_empty() {
            return Ok(Plan::default());
        }
        let mut plan = Plan::default();
        let mut made: Vec<(u32, Made)> = Vec::new();
        for wall in [Wall::Front, Wall::Back, Wall::Left, Wall::Right] {
            let mut groups = Vec::new();
            if !openings.iter().any(|o| o.wall == wall) {
                continue;
            }
            let facts = self.facts(wall);
            for o in openings.iter().filter(|o| o.wall == wall) {
                self.fits_wall(o, &facts, openings)?;
                let [u0, u1, v0, v1] = o.extent();
                let notch = hundredths(v0) < hundredths(UNDER_A_HOLE);
                groups.push(Group { numbers: vec![o.number], notch, u0, u1, v0, v1, round: o.rounding });
            }
            let groups = merged(groups);
            for group in &groups {
                self.group_fits(wall, group, &facts, openings)?;
            }
            for group in groups {
                self.cut_group(wall, &group, &facts, &mut plan, &mut made);
            }
        }
        self.top_openings(openings, &mut plan, &mut made)?;
        // in the order the openings were given
        plan.made = openings.iter().filter_map(|o| made.iter().find(|(n, _)| *n == o.number).copied()).collect();
        Ok(plan)
    }

    /// The plan for a suggestion's sake: none while a suggestion is already being checked (its
    /// own refusals' suggestions are not checked again, so that two openings never ask after
    /// each other without end).
    fn checked_plan(&self, openings: &[Opening]) -> Option<Result<Plan, Refusal>> {
        thread_local!(static CHECKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if CHECKING.with(|c| c.replace(true)) {
            return None;
        }
        let plan = self.openings_plan(openings);
        CHECKING.with(|c| c.set(false));
        Some(plan)
    }

    /// How high above the board's top a standoff or a corner pillar stands: a standoff to the
    /// board's underside, a pillar to the split, level with the board's top.
    fn standoff_top(&self, kind: &str) -> f64 {
        if kind == "corner pillar" {
            0.0
        } else {
            -self.board_thickness()
        }
    }

    /// The rules one wall opening must keep on its own.
    fn fits_wall(&self, o: &Opening, facts: &Facts, openings: &[Opening]) -> Result<(), Refusal> {
        let [u0, u1, v0, v1] = o.extent();
        let label = o.label();
        // a strip of wall stays between the opening and the cover's top; over a notch a wider one
        let strip = if hundredths(v0) < hundredths(UNDER_A_HOLE) { NOTCH_STRIP } else { STRIP };
        let highest = rounded(self.room_above() - strip);
        let room = step_down(facts.u_max - facts.u_min);
        if hundredths(o.width) > hundredths(room) {
            // a round opening is as high as wide
            let most = if o.shape == Shape::Round { room.min(step_down(highest - v0)) } else { room };
            let fit = if most >= WIDTH.min { format!("use {}", range_text(WIDTH.min, most)) } else { "move it lower first".into() };
            return Err(Refusal {
                field: WIDTH.key,
                message: format!(
                    "{label}: {} {} mm is too large for the wall between its corner legs: {fit}.",
                    o.width_title(),
                    shown(o.width)
                ),
            });
        }
        if hundredths(u0) < hundredths(facts.u_min) || hundredths(u1) > hundredths(facts.u_max) {
            let spans = self.places(o, facts, openings);
            let fit = if spans.is_empty() { "use a narrower opening".to_string() } else { format!("use {}", spans_text(&spans)) };
            return Err(Refusal {
                field: POSITION.key,
                message: format!(
                    "{label}: {} {} mm leaves a corner leg under {} mm or runs off the wall: {fit}.",
                    POSITION.title,
                    shown(o.position),
                    shown(CORNER_LEG),
                ),
            });
        }
        // not into the floor: the base's rim stands on it
        let lowest = rounded(-(self.board_thickness() + self.standoff_height()));
        if hundredths(v0) < hundredths(lowest) {
            return Err(Refusal {
                field: ABOVE.key,
                message: format!(
                    "{label}: {} {} mm is below the floor's upper side: use {} mm or more.",
                    ABOVE.title,
                    shown(v0),
                    shown(step_up(lowest))
                ),
            });
        }
        if hundredths(v1) > hundredths(highest) {
            let (field, what) = if o.shape == Shape::Round { (WIDTH.key, "diameter") } else { (HEIGHT.key, "height") };
            // the tallest that keeps the strip, and keeps it too when the opening is then taken
            // into a notch beside it (which needs the wider strip)
            let sized = |tall: f64| {
                let mut with: Vec<Opening> = openings.to_vec();
                for p in with.iter_mut().filter(|p| p.number == o.number) {
                    if o.shape == Shape::Round { p.width = tall } else { p.height = tall }
                }
                with
            };
            let refused_again = |tall: f64| matches!(self.checked_plan(&sized(tall)), Some(Err(r)) if r.field == field);
            let tallest = [step_down(highest - v0), step_down(self.room_above() - NOTCH_STRIP - v0)]
                .into_iter()
                .find(|&tall| hundredths(tall) >= hundredths(HEIGHT.min) && !refused_again(tall));
            // a larger room only when it alone lets the openings be cut
            // the field's value: the room less the extra room above
            let room = rounded(v1 + strip - self.extra_above()).max(crate::field::ROOM_ABOVE.min);
            let room_fits = !matches!(self.with(&crate::field::ROOM_ABOVE, room).checked_plan(openings), Some(Err(_)));
            let room = |or: &str| if room_fits { format!("{or}a Room above the board of at least {} mm", shown(room)) } else { String::new() };
            let fit = match tallest {
                Some(tall) => format!("use a {what} of at most {} mm{}", shown(tall), room(", or ")),
                None if room_fits => format!("use {}", room("")),
                None => "move it lower, or remove an opening beside it".to_string(),
            };
            return Err(Refusal {
                field,
                message: format!(
                    "{label}: {} {} mm with its lower edge {} mm above the board leaves less than {} mm of wall under the cover's top: {fit}.",
                    if o.shape == Shape::Round { o.width_title() } else { HEIGHT.title.into() },
                    shown(o.height),
                    shown(v0),
                    shown(strip),
                ),
            });
        }
        Ok(())
    }

    /// A cut must not go through what holds a screw column, nor into a standoff that touches
    /// the wall. The rule is about the cut through the wall only: a column, block or web may
    /// stand behind an opening's place without touching the wall there (the trial board's
    /// USB-C socket sits 0.45 mm from a column that stands 1.75 mm behind its opening). Whether
    /// the connector's place behind the opening is free is not known here: an opening is wider
    /// than its connector, and only the connector's own size could tell. So a column behind an
    /// opening is noted in the reply, not refused.
    fn group_fits(&self, wall: Wall, group: &Group, facts: &Facts, openings: &[Opening]) -> Result<(), Refusal> {
        let one = (group.numbers.len() == 1).then(|| openings.iter().find(|o| o.number == group.numbers[0])).flatten();
        let who = match one {
            Some(o) => o.label(),
            None => format!(
                "Openings {} on {}, cut as one {} from {} to {} mm,",
                list(&group.numbers),
                wall.phrase(),
                if group.notch { "notch" } else { "hole" },
                shown(group.u0),
                shown(group.u1)
            ),
        };
        // where a single opening could go instead: clear of every block, web and standoff in
        // its way at once
        let fit = |_: f64, _: f64| -> String {
            let Some(o) = one else { return "move them away from it, or 4 mm or more apart".into() };
            let spans = self.places(o, facts, openings);
            if spans.is_empty() {
                "use a narrower opening".into()
            } else {
                format!("use a {} of {}", POSITION.title.to_lowercase(), spans_text(&spans))
            }
        };
        // a closed hole taken into a notch may reach higher than a notch may
        let highest = rounded(self.room_above() - NOTCH_STRIP);
        if group.notch && hundredths(group.v1) > hundredths(highest) {
            let room = rounded(group.v1 + NOTCH_STRIP - self.extra_above()).max(crate::field::ROOM_ABOVE.min);
            let fit = if !matches!(self.with(&crate::field::ROOM_ABOVE, room).checked_plan(openings), Some(Err(_))) {
                format!("use a Room above the board of at least {} mm, or move them 4 mm or more apart", shown(room))
            } else {
                "move them 4 mm or more apart".to_string()
            };
            return Err(Refusal {
                field: HEIGHT.key,
                message: format!("{who} would leave less than {} mm of wall over the notch, under the cover's top: {fit}.", shown(NOTCH_STRIP)),
            });
        }
        if hundredths(group.v1) > hundredths(GROOVE_DEPTH) {
            for &(a0, a1, kind) in &facts.holds {
                if overlap(group.u0, group.u1, a0 - EDGE_CLEAR, a1 + EDGE_CLEAR) {
                    return Err(Refusal {
                        field: POSITION.key,
                        message: format!(
                            "{who} would cut the {kind} that holds a screw column (it joins the wall from {} to {} mm): {}.",
                            shown(a0),
                            shown(a1),
                            fit(a0, a1)
                        ),
                    });
                }
            }
        }
        for &(a0, a1, kind) in &facts.standoffs {
            let top = self.standoff_top(kind);
            if hundredths(group.v0) < hundredths(top) && overlap(group.u0, group.u1, a0 - EDGE_CLEAR, a1 + EDGE_CLEAR) {
                // a lower edge over the standoff: offered when raising the opening (each of
                // the group's that is lower) to it is taken; for a group, said for each
                let raised: Vec<Opening> = openings
                    .iter()
                    .map(|o| if group.numbers.contains(&o.number) && hundredths(o.above) < hundredths(top) { Opening { above: top, ..*o } } else { *o })
                    .collect();
                // not for a group with a board's own connector opening: raising it would leave
                // the connector behind the wall (the review of 2026-12-05, F4)
                let has_connector = openings.iter().any(|o| group.numbers.contains(&o.number) && self.is_connector_opening(o));
                let lower = match self.checked_plan(&raised) {
                    _ if has_connector => String::new(),
                    Some(Err(_)) => String::new(),
                    _ if one.is_some() => format!(", or a lower edge of {} mm or more above the board", shown(top)),
                    _ => format!(", or a lower edge of {} mm or more above the board for each of them", shown(top)),
                };
                return Err(Refusal {
                    field: POSITION.key,
                    message: format!(
                        "{who} would cut the {kind} that touches the wall from {} to {} mm: {}{lower}.",
                        shown(a0),
                        shown(a1),
                        fit(a0, a1),
                    ),
                });
            }
        }
        Ok(())
    }

    /// The cuts of one group on a wall, with what they remove and what there is to say.
    fn cut_group(&self, wall: Wall, group: &Group, facts: &Facts, plan: &mut Plan, made: &mut Vec<(u32, Made)>) {
        let width = group.u1 - group.u0;
        let together = group.numbers.len() > 1;
        if together {
            plan.merged.push((wall, group.numbers.clone()));
        }
        let cut = |part: Part, v0: f64, v1: f64, form: Form| Cut {
            part,
            wall,
            openings: group.numbers.clone(),
            u0: group.u0,
            u1: group.u1,
            v0,
            v1,
            form,
        };
        let how;
        if !group.notch {
            // closed holes: one keeps its shape, several become the rectangle round them
            let radius = if together { 0.0 } else { group.round };
            plan.cover_removed += self.wall() * hole_area(width, group.v1 - group.v0, radius);
            plan.cuts.push(cut(Part::Cover, group.v0, group.v1, Form::Hole { radius }));
            how = Made::Hole;
            if together {
                plan.notes.push(format!(
                    "Openings {} on {} are cut as one hole {} mm wide: less than {} mm of wall would stand between them.",
                    list(&group.numbers),
                    wall.phrase(),
                    shown(width),
                    shown(STRIP)
                ));
            }
        } else {
            let in_cover = hundredths(group.v1) > 0;
            // the base's lip stands LIP_HEIGHT above the split: an opening whose lower edge is
            // under its top would leave the lip in front of the connector, so it goes there too
            let in_base = hundredths(group.v0) < hundredths(LIP_HEIGHT);
            let below = (-group.v0).max(0.0);
            if in_cover {
                // the upper corners' rounding, where the notch is high enough above the groove
                let mut round = group.round.min(width / 2.0);
                if hundredths(group.v1 - round) < hundredths(GROOVE_DEPTH) {
                    round = 0.0;
                }
                // as the cut is made (from 1 under the split, upper corners only)
                let (round_cut, ..) = rounding(width, group.v1 + 1.0, round, false);
                plan.cover_removed += self.wall() * (width * group.v1 - (2.0 - PI / 2.0) * round_cut * round_cut)
                    - (self.lip_width() + self.joint_gap()) * GROOVE_DEPTH.min(group.v1) * width;
                plan.cuts.push(cut(Part::Cover, 0.0, group.v1, Form::Notch { round }));
            }
            if in_base {
                plan.base_removed += self.wall() * width * below + self.lip_width() * LIP_HEIGHT * width;
                plan.cuts.push(cut(Part::Base, -below, 0.0, Form::Notch { round: 0.0 }));
            }
            how = match (in_base, in_cover) {
                (true, true) if below > 0.0 => Made::NotchInBaseAndCover,
                (true, true) => Made::NotchInCoverAndLip,
                (true, false) => Made::NotchInBase,
                _ => Made::NotchInCover,
            };
            if together {
                plan.notes.push(format!(
                    "Openings {} on {} are cut as one notch {} mm wide: the legs of wall between them would be under {} mm.",
                    list(&group.numbers),
                    wall.phrase(),
                    shown(width),
                    shown(NARROWEST_LEG)
                ));
            }
            // only the corner legs left beside it: the wall above hangs from the strip under the top
            if in_cover
                && hundredths(group.u0 - facts.u_min) < hundredths(NARROWEST_LEG)
                && hundredths(facts.u_max - group.u1) < hundredths(NARROWEST_LEG)
            {
                let who = if together { format!("openings {}", list(&group.numbers)) } else { format!("opening {}", group.numbers[0]) };
                plan.notes.push(format!(
                    "The notch of {who} leaves only the corner legs of {} beside it: the wall over it hangs from the strip under the top.",
                    wall.phrase()
                ));
            }
        }
        made.extend(group.numbers.iter().map(|n| (*n, how)));
        // a screw column behind the cut in the cover
        if hundredths(group.v1) > hundredths(FOOT_GAP) {
            for &(a0, a1, behind) in &facts.columns {
                // a column further in than a web would reach is not in a connector's way here
                if behind < REACH && overlap(group.u0, group.u1, a0, a1) {
                    let who = if together { format!("openings {}", list(&group.numbers)) } else { format!("opening {}", group.numbers[0]) };
                    plan.notes.push(format!(
                        "A screw column stands {} mm behind {who} on {}, from {} to {} mm along it: what passes through there must clear it.",
                        shown(behind),
                        wall.phrase(),
                        shown(a0.max(group.u0)),
                        shown(a1.min(group.u1))
                    ));
                }
            }
        }
    }

    /// The Top's openings: plain cuts through the cover's top, never merged.
    /// What is joined to the top, in the board's frame: the columns, what holds them, the
    /// pads and the pressers.
    fn top_taken(&self) -> Vec<[f64; 4]> {
        let screw = self.screw_sizes();
        let (bx, by) = self.board_corner();
        let board = |r: Rect| [r.x0 - bx, r.x1 - bx, r.y0 - by, r.y1 - by];
        let mut taken: Vec<[f64; 4]> = self.hold_rects().into_iter().map(board).collect();
        for column in self.columns() {
            let (x, y) = self.column_centre(&column);
            taken.push(board(Rect::round(x, y, screw.column)));
        }
        for (pad, _, _) in self.press_rects() {
            taken.push(board(pad));
        }
        for (wall, u) in self.supports() {
            taken.push(board(self.support_rect(wall, u, self.support_reach_at(wall))));
        }
        taken
    }

    fn top_openings(&self, openings: &[Opening], plan: &mut Plan, made: &mut Vec<(u32, Made)>) -> Result<(), Refusal> {
        // clear of the walls' inside and of the round inside corners
        let margin = self.inside_corner_radius().max(STRIP);
        let taken = self.top_taken();
        let bounds = [
            (step_up(-self.margin(LEFT) + margin + EDGE_CLEAR), step_down(self.board_length() + self.margin(RIGHT) - margin - EDGE_CLEAR)),
            (step_up(-self.margin(FRONT) + margin + EDGE_CLEAR), step_down(self.board_width() + self.margin(BACK) - margin - EDGE_CLEAR)),
        ];
        let tops: Vec<&Opening> = openings.iter().filter(|o| o.wall == Wall::Top).collect();
        for (i, o) in tops.iter().enumerate() {
            let [u0, u1, v0, v1] = o.extent();
            let label = o.label();
            // what this one must keep clear of: what is joined to the top, the earlier openings
            let mut clear: Vec<([f64; 4], f64, Option<u32>)> = taken.iter().map(|t| (*t, EDGE_CLEAR, None)).collect();
            clear.extend(tops[..i].iter().map(|p| (p.extent(), 0.0, Some(p.number))));
            let hits = |[a0, a1, b0, b1]: [f64; 4], gap: f64, [p0, p1, q0, q1]: [f64; 4]| {
                overlap(a0, a1, p0 - gap, p1 + gap) && overlap(b0, b1, q0 - gap, q1 + gap)
            };
            // where it could go along (axis 0) or across (axis 1), the other kept
            let places = |axis: usize| -> Vec<(f64, f64)> {
                let (size, (lo, hi)) = if axis == 0 { (o.width, bounds[0]) } else { (o.height, bounds[1]) };
                let half = size / 2.0;
                let in_line: Vec<(f64, f64)> = clear
                    .iter()
                    .filter(
                        |(t, gap, _)| {
                            if axis == 0 {
                                overlap(v0, v1, t[2] - gap, t[3] + gap)
                            } else {
                                overlap(u0, u1, t[0] - gap, t[1] + gap)
                            }
                        },
                    )
                    .map(|(t, gap, _)| {
                        if axis == 0 {
                            (t[0] - gap + EDGE_CLEAR, t[1] + gap - EDGE_CLEAR)
                        } else {
                            (t[2] - gap + EDGE_CLEAR, t[3] + gap - EDGE_CLEAR)
                        }
                    })
                    .collect();
                let fits = |at: f64| {
                    let moved = if axis == 0 { Opening { position: at, ..**o } } else { Opening { across: at, ..**o } };
                    let e = moved.extent();
                    let (m0, m1) = if axis == 0 { (e[0], e[1]) } else { (e[2], e[3]) };
                    hundredths(m0) >= hundredths(lo)
                        && hundredths(m1) <= hundredths(hi)
                        && clear.iter().all(|(t, gap, _)| !hits(e, *gap, *t))
                };
                if crate::budget::plain() {
                    return Vec::new();
                }
                let spans = free_spans(lo + half, hi - half, half, &in_line, fits);
                self.support_filter(o, openings, &spans, axis == 1)
            };
            for (axis, field, size, low, high) in [(0, &POSITION, o.width, u0, u1), (1, &ACROSS, o.height, v0, v1)] {
                let (least, most) = bounds[axis];
                if hundredths(low) < hundredths(least) || hundredths(high) > hundredths(most) {
                    let spans = places(axis);
                    if hundredths(size) > hundredths(most - least) {
                        // too large that way wherever it is: the size is what to change
                        let (key, title) = match (axis, o.shape) {
                            (_, Shape::Round) => (WIDTH.key, o.width_title()),
                            (0, _) => (WIDTH.key, WIDTH.title.to_string()),
                            _ => (HEIGHT.key, HEIGHT.title.to_string()),
                        };
                        return Err(Refusal {
                            field: key,
                            message: format!(
                                "{label}: {title} {} mm is too large for the top between its walls: use a {} of at most {} mm.",
                                shown(size),
                                title.to_lowercase(),
                                shown(step_down(most - least))
                            ),
                        });
                    }
                    let fit = if spans.is_empty() { "move it the other way first".into() } else { format!("use {}", spans_text(&spans)) };
                    let value = if axis == 0 { o.position } else { o.across };
                    return Err(Refusal {
                        field: field.key,
                        message: format!(
                            "{label}: {} {} mm puts it less than {} mm from a wall's inside or off the top: {fit}.",
                            field.title,
                            shown(value),
                            shown(margin)
                        ),
                    });
                }
            }
            // not over a screw column or what holds it (both are joined to the top), nor over
            // an earlier opening
            if let Some(([x0, x1, y0, y1], _, other)) = clear.iter().find(|(t, gap, _)| hits([u0, u1, v0, v1], *gap, *t)) {
                let spans = places(0);
                let fit = if spans.is_empty() {
                    "move it clear of that".to_string()
                } else {
                    format!("use a {} of {}", POSITION.title.to_lowercase(), spans_text(&spans))
                };
                let message = match other {
                    None => format!(
                        "{label} is over {}, which is joined to the top from {} to {} mm along and {} to {} mm across: {fit}.",
                        if self.supports().is_empty() { "a screw column or what holds it" } else { "a screw column, what holds it or a presser" },
                        shown(*x0),
                        shown(*x1),
                        shown(*y0),
                        shown(*y1)
                    ),
                    Some(number) => format!("{label} overlaps opening {number}: {fit}, or make the two one opening."),
                };
                return Err(Refusal { field: POSITION.key, message });
            }
            plan.cover_removed += self.top() * hole_area(u1 - u0, v1 - v0, o.rounding);
            plan.cuts.push(Cut {
                part: Part::Cover,
                wall: Wall::Top,
                openings: vec![o.number],
                u0,
                u1,
                v0,
                v1,
                form: Form::Hole { radius: o.rounding },
            });
            made.push((o.number, Made::TopHole));
        }
        Ok(())
    }

    /// The solids a cut is made with, in the design's millimetres: one to six of them.
    pub fn tools(&self, cut: &Cut) -> Vec<Tool> {
        let place = self.footprint();
        let (bx, by) = self.board_corner();
        let split = self.split();
        let (rects, discs) = match (cut.part, cut.form) {
            // from below the cover's lower edge, so that the notch is open there
            (Part::Cover, Form::Notch { round }) => pieces(cut.u0, cut.u1, -1.0, cut.v1, round, false),
            // from above the lip down
            (Part::Base, Form::Notch { .. }) => pieces(cut.u0, cut.u1, cut.v0, LIP_HEIGHT + 0.5, 0.0, false),
            (_, Form::Hole { radius }) => pieces(cut.u0, cut.u1, cut.v0, cut.v1, radius, true),
        };
        // the cut's reach through the wall: from outside it to just past its inside
        let wall = self.wall();
        let (n0, n1) = match cut.wall {
            Wall::Front => (place.y0 - OUTSIDE, place.y0 + wall + INSIDE),
            Wall::Back => (place.y1 - wall - INSIDE, place.y1 + OUTSIDE),
            Wall::Left => (place.x0 - OUTSIDE, place.x0 + wall + INSIDE),
            Wall::Right => (place.x1 - wall - INSIDE, place.x1 + OUTSIDE),
            Wall::Top => (self.ceiling() - INSIDE, self.outside_height() + OUTSIDE),
        };
        let mut tools = Vec::new();
        for [u0, u1, v0, v1] in rects {
            tools.push(match cut.wall {
                Wall::Front | Wall::Back => Tool::Box { min: [bx + u0, n0, split + v0], max: [bx + u1, n1, split + v1] },
                Wall::Left | Wall::Right => Tool::Box { min: [n0, by + u0, split + v0], max: [n1, by + u1, split + v1] },
                Wall::Top => Tool::Box { min: [bx + u0, by + v0, n0], max: [bx + u1, by + v1, n1] },
            });
        }
        for [u, v, r] in discs {
            let (axis, base) = match cut.wall {
                Wall::Front | Wall::Back => ('Y', [bx + u, n0, split + v]),
                Wall::Left | Wall::Right => ('X', [n0, by + u, split + v]),
                Wall::Top => ('Z', [bx + u, by + v, n0]),
            };
            tools.push(Tool::Cylinder { axis, base, diameter: 2.0 * r, length: rounded(n1 - n0) });
        }
        tools
    }
}

/// Merges the groups of one wall until none is left to merge: two notches with less than a
/// leg's width between them become one; a notch takes in a closed hole less than a leg's width
/// from it sideways, unless the hole is a leg's width or more above the notch's top; two closed
/// holes become one when less than a strip of wall would stand between them. This is also what
/// keeps the base from a lone strip of lip or a tab of rim narrower than a leg: what would stand
/// between two notches is swallowed by the merged notch, and the reply says so.
fn merged(mut groups: Vec<Group>) -> Vec<Group> {
    let gap = |a0: f64, a1: f64, b0: f64, b1: f64| hundredths(a0.max(b0)) - hundredths(a1.min(b1));
    loop {
        let mut pair = None;
        'search: for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let (a, b) = (&groups[i], &groups[j]);
                let sideways = gap(a.u0, a.u1, b.u0, b.u1);
                let upright = gap(a.v0, a.v1, b.v0, b.v1);
                let together = if a.notch && b.notch {
                    sideways < hundredths(NARROWEST_LEG)
                } else if a.notch || b.notch {
                    // a hole beside a notch leaves a leg between them, unless a band of wall at
                    // least a leg wide runs between the hole and the notch's top
                    sideways < hundredths(NARROWEST_LEG) && upright < hundredths(NARROWEST_LEG)
                } else {
                    sideways < hundredths(STRIP) && gap(a.v0, a.v1, b.v0, b.v1) < hundredths(STRIP)
                };
                if together {
                    pair = Some((i, j));
                    break 'search;
                }
            }
        }
        let Some((i, j)) = pair else { break };
        let b = groups.remove(j);
        let a = &mut groups[i];
        // the taller one's rounding
        if b.v1 > a.v1 {
            a.round = b.round;
        }
        a.notch |= b.notch;
        a.numbers.extend(b.numbers);
        a.numbers.sort_unstable();
        (a.u0, a.u1) = (a.u0.min(b.u0), a.u1.max(b.u1));
        (a.v0, a.v1) = (a.v0.min(b.v0), a.v1.max(b.v1));
    }
    groups.sort_by(|a, b| a.u0.total_cmp(&b.u0));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::*;

    fn case() -> CaseSpec {
        CaseSpec::default()
    }

    /// The trial board's case: a Raspberry Pi 4 with 18 mm above the board.
    fn pi() -> CaseSpec {
        case().with(&ROOM_ABOVE, 18.0)
    }

    fn on(number: u32, wall: Wall, shape: Shape, position: f64, width: f64, above: f64, height: f64) -> Opening {
        Opening { number, wall, shape, width, height, position, across: 0.0, above, rounding: 1.0 }.settled().unwrap()
    }

    fn top(number: u32, shape: Shape, position: f64, across: f64, width: f64, height: f64) -> Opening {
        Opening { number, wall: Wall::Top, shape, width, height, position, across, above: 0.0, rounding: 1.0 }.settled().unwrap()
    }

    /// The Pi 4's openings: centres and connector sizes from the maker's drawing and DXF, each
    /// opening with room for the plug as in the trial case.
    fn pi_openings() -> Vec<Opening> {
        vec![
            // USB-C at 11.2: 13 wide, from 2.15 under the board's top to 5.35 above
            on(1, Wall::Front, Shape::Rounded, 11.2, 13.0, -2.15, 7.5),
            // micro-HDMI at 26.0 and 39.5: 13 wide each, -2.5 to 5.5
            on(2, Wall::Front, Shape::Rounded, 26.0, 13.0, -2.5, 8.0),
            on(3, Wall::Front, Shape::Rounded, 39.5, 13.0, -2.5, 8.0),
            // audio jack at 54.0: round 7, its centre 3 above the board
            on(4, Wall::Front, Shape::Round, 54.0, 7.0, -0.5, 7.0),
            // USB stacks at 9.0 and 27.0 (14.7 and 14.5 across their tabs): 15.5 wide, to 16.5
            on(5, Wall::Right, Shape::Rounded, 9.0, 15.5, -0.5, 17.0),
            on(6, Wall::Right, Shape::Rounded, 27.0, 15.5, -0.5, 17.0),
            // Ethernet at 45.75 (15.51 wide, 13.5 high): 17 wide, to 14
            on(7, Wall::Right, Shape::Rounded, 45.75, 17.0, -0.5, 14.5),
            // microSD under the board at 28: 14 wide, down to 4 under the board's underside
            on(8, Wall::Left, Shape::Rectangle, 28.0, 14.0, -5.6, 4.0),
        ]
    }

    fn message(spec: &CaseSpec, openings: &[Opening]) -> String {
        spec.openings_plan(openings).expect_err("should be refused").message
    }

    #[test]
    fn the_walls_are_named_from_the_board_s_first_corner() {
        let names: Vec<&str> = Wall::ALL.iter().map(Wall::name).collect();
        assert_eq!(names, ["Front", "Back", "Left", "Right", "Top"]);
        for wall in Wall::ALL {
            assert_eq!(Wall::from_name(wall.name()), Some(wall));
        }
        assert_eq!(Wall::from_name("front"), None);
        for shape in Shape::ALL {
            assert_eq!(Shape::from_name(shape.name()), Some(shape));
        }
        // Front is the long wall at the first corner (-Y), Left the short wall there (-X): an
        // opening at u = 10 on each is cut at x = 13 through y = 0, and at y = 13 through x = 0
        let spec = case();
        let through = |wall: Wall| {
            let plan = spec.openings_plan(&[on(1, wall, Shape::Rectangle, 10.0, 6.0, 5.0, 4.0)]).unwrap();
            match spec.tools(&plan.cuts[0])[0] {
                Tool::Box { min, max } => (min, max),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(through(Wall::Front), ([10.0, -0.5, 13.6], [16.0, 2.05, 17.6]));
        assert_eq!(through(Wall::Back), ([10.0, 59.95, 13.6], [16.0, 62.5, 17.6]));
        assert_eq!(through(Wall::Left), ([-0.5, 10.0, 13.6], [2.05, 16.0, 17.6]));
        assert_eq!(through(Wall::Right), ([88.95, 10.0, 13.6], [91.5, 16.0, 17.6]));
    }

    #[test]
    fn a_picked_point_tells_its_wall() {
        let spec = case().with(&POS_X, 100.0).with(&POS_Y, -50.0);
        // outside 100..191, -50..12, 0..26.6
        assert_eq!(spec.wall_at([140.0, -50.0, 15.0]), Some(Wall::Front));
        assert_eq!(spec.wall_at([140.0, 12.0, 15.0]), Some(Wall::Back));
        assert_eq!(spec.wall_at([100.0, -20.0, 5.0]), Some(Wall::Left));
        assert_eq!(spec.wall_at([191.0, -20.0, 5.0]), Some(Wall::Right));
        assert_eq!(spec.wall_at([140.0, -20.0, 26.6]), Some(Wall::Top));
        // on a round corner: the nearer face
        assert_eq!(spec.wall_at([100.4, -49.0, 10.0]), Some(Wall::Left));
        assert_eq!(spec.wall_at([101.0, -49.6, 10.0]), Some(Wall::Front));
        // the inside of a wall is still that wall
        assert_eq!(spec.wall_at([140.0, -48.0, 15.0]), Some(Wall::Front));
        // the underside and the floor inside are no wall
        assert_eq!(spec.wall_at([140.0, -20.0, 0.0]), None);
        assert_eq!(spec.wall_at([140.0, -20.0, 2.0]), None);
    }

    #[test]
    fn an_opening_is_settled_by_its_shape() {
        let o = Opening { shape: Shape::Round, width: 7.004, height: 99.0, rounding: 3.0, ..Opening::default() }.settled().unwrap();
        assert_eq!((o.width, o.height, o.rounding), (7.0, 7.0, 3.5));
        let o = Opening { shape: Shape::Slot, width: 20.0, height: 3.0, ..Opening::default() }.settled().unwrap();
        assert_eq!(o.rounding, 1.5);
        let o = Opening { shape: Shape::Rectangle, rounding: 9.0, ..Opening::default() }.settled().unwrap();
        assert_eq!(o.rounding, 0.0);
        // on the Top the height above the board is not used; on a wall the place across is not
        let o = Opening { wall: Wall::Top, above: 999.0, ..Opening::default() }.settled().unwrap();
        assert_eq!(o.above, 0.0);
        let o = Opening { across: 999.0, ..Opening::default() }.settled().unwrap();
        assert_eq!(o.across, 0.0);
        assert_eq!(Opening::default().label(), "Opening 1 on the Front wall");
        assert_eq!(Opening { wall: Wall::Top, number: 12, ..Opening::default() }.label(), "Opening 12 on the Top");
    }

    #[test]
    fn an_opening_s_values_keep_their_ranges() {
        let refused = |o: Opening| o.settled().unwrap_err().message;
        assert_eq!(refused(Opening { width: 0.5, ..Opening::default() }), "Width 0.5 mm is too small: use 1 to 390 mm.");
        assert_eq!(refused(Opening { width: 390.01, ..Opening::default() }), "Width 390.01 mm is too large: use 1 to 390 mm.");
        assert_eq!(refused(Opening { height: 0.99, ..Opening::default() }), "Height 0.99 mm is too small: use 1 to 300 mm.");
        assert_eq!(refused(Opening { height: 301.0, ..Opening::default() }), "Height 301 mm is too large: use 1 to 300 mm.");
        assert_eq!(
            refused(Opening { position: -10.01, ..Opening::default() }),
            "Position along the wall -10.01 mm is too small: use -10 to 410 mm."
        );
        assert_eq!(
            refused(Opening { position: 411.0, ..Opening::default() }),
            "Position along the wall 411 mm is too large: use -10 to 410 mm."
        );
        assert_eq!(
            refused(Opening { above: -55.01, ..Opening::default() }),
            "Lower edge above the board -55.01 mm is too small: use -55 to 300 mm."
        );
        assert_eq!(
            refused(Opening { above: 300.01, ..Opening::default() }),
            "Lower edge above the board 300.01 mm is too large: use -55 to 300 mm."
        );
        assert_eq!(refused(Opening { rounding: -0.01, ..Opening::default() }), "Corner rounding -0.01 mm is too small: use 0 to 50 mm.");
        assert_eq!(refused(Opening { rounding: 50.01, ..Opening::default() }), "Corner rounding 50.01 mm is too large: use 0 to 50 mm.");
        assert_eq!(
            refused(Opening { rounding: 3.01, ..Opening::default() }),
            "Corner rounding 3.01 mm is too large for an opening 12 x 6 mm: use 0 to 3 mm."
        );
        let top = Opening { wall: Wall::Top, ..Opening::default() };
        assert_eq!(refused(Opening { across: -11.0, ..top }), "Position across the top -11 mm is too small: use -10 to 410 mm.");
        assert_eq!(refused(Opening { across: 410.01, ..top }), "Position across the top 410.01 mm is too large: use -10 to 410 mm.");
        assert_eq!(refused(Opening { width: f64::NAN, ..Opening::default() }), "Width must be a number: use 1 to 390 mm.");
        // what does not count is not checked: a round opening's height, a wall opening's place across
        assert!(Opening { shape: Shape::Round, height: 0.0, ..Opening::default() }.settled().is_ok());
        assert!(Opening { across: 9999.0, ..Opening::default() }.settled().is_ok());
    }

    /// An opening with 4 mm of wall under it is a closed hole; one that starts lower is a notch
    /// from the cover's lower edge, and what of it lies under the split is cut from the base's
    /// rim down.
    #[test]
    fn an_opening_is_a_hole_or_a_notch_by_the_wall_under_it() {
        let spec = case();
        let made = |above: f64, height: f64| {
            let plan = spec.openings_plan(&[on(1, Wall::Back, Shape::Rectangle, 30.0, 10.0, above, height)]).unwrap();
            (plan.made[0].1, plan.cuts)
        };
        let (how, cuts) = made(4.0, 5.0);
        assert_eq!(how, Made::Hole);
        assert_eq!(cuts.len(), 1);
        assert_eq!((cuts[0].part, cuts[0].v0, cuts[0].v1, cuts[0].form), (Part::Cover, 4.0, 9.0, Form::Hole { radius: 0.0 }));
        // a hundredth lower: a notch from the split up to the opening's top; the base is whole
        let (how, cuts) = made(3.99, 5.0);
        assert_eq!(how, Made::NotchInCover);
        assert_eq!(cuts.len(), 1);
        assert_eq!((cuts[0].part, cuts[0].v0, cuts[0].v1), (Part::Cover, 0.0, 8.99));
        // across the split: in the cover up to its top, in the base down to its lower edge
        let (how, cuts) = made(-2.0, 7.0);
        assert_eq!(how, Made::NotchInBaseAndCover);
        assert_eq!((cuts[0].part, cuts[0].v0, cuts[0].v1), (Part::Cover, 0.0, 5.0));
        assert_eq!((cuts[1].part, cuts[1].v0, cuts[1].v1), (Part::Base, -2.0, 0.0));
        // wholly under the split (a card slot under the board): the base's rim only
        let (how, cuts) = made(-5.0, 3.0);
        assert_eq!(how, Made::NotchInBase);
        assert_eq!(cuts.len(), 1);
        assert_eq!((cuts[0].part, cuts[0].v0), (Part::Base, -5.0));
        assert_eq!(Made::NotchInBaseAndCover.name(), "notch in base and cover");
        // a lower edge above the split but under the lip's top (1.5): the lip goes under the
        // notch, else it would stand in front of the connector; from 1.5 up the lip stays
        for above in [0.0, 1.49] {
            let (how, cuts) = made(above, 5.0);
            assert_eq!(how, Made::NotchInCoverAndLip, "{above}");
            assert_eq!((cuts[1].part, cuts[1].v0, cuts[1].v1), (Part::Base, 0.0, 0.0));
            assert_eq!(spec.tools(&cuts[1]), [Tool::Box { min: [28.0, 59.95, 8.6], max: [38.0, 62.5, 10.6] }]);
        }
        let plan = spec.openings_plan(&[on(1, Wall::Back, Shape::Rectangle, 30.0, 10.0, 0.0, 5.0)]).unwrap();
        assert!((plan.base_removed - 0.9 * 1.5 * 10.0).abs() < 1e-9);
        assert_eq!(made(1.5, 5.0).0, Made::NotchInCover);
        assert_eq!(Made::NotchInCoverAndLip.name(), "notch in the cover and the base's lip");
    }

    #[test]
    fn two_notches_with_a_thin_leg_between_them_are_one() {
        let spec = case();
        let pair = |gap: f64| {
            let a = on(1, Wall::Back, Shape::Rectangle, 20.0, 10.0, -1.0, 5.0);
            let b = on(2, Wall::Back, Shape::Rectangle, 30.0 + gap, 10.0, 0.0, 9.0);
            spec.openings_plan(&[a, b]).unwrap()
        };
        // a leg of 4: two notches
        let apart = pair(4.0);
        assert!(apart.merged.is_empty());
        assert_eq!(apart.cuts.iter().filter(|c| c.part == Part::Cover).count(), 2);
        // a leg of 3.99: one notch as wide as both, as tall as the taller, as deep as the deeper
        let one = pair(3.99);
        assert_eq!(one.merged, [(Wall::Back, vec![1, 2])]);
        let cover: Vec<&Cut> = one.cuts.iter().filter(|c| c.part == Part::Cover).collect();
        assert_eq!(cover.len(), 1);
        assert_eq!((cover[0].u0, cover[0].u1, cover[0].v1, cover[0].openings.clone()), (15.0, 38.99, 9.0, vec![1, 2]));
        let base: Vec<&Cut> = one.cuts.iter().filter(|c| c.part == Part::Base).collect();
        assert_eq!((base[0].u0, base[0].u1, base[0].v0), (15.0, 38.99, -1.0));
        assert_eq!(
            one.notes,
            ["Openings 1 and 2 on the Back wall are cut as one notch 23.99 mm wide: the legs of wall between them would be under 4 mm."]
        );
        assert_eq!(one.made, [(1, Made::NotchInBaseAndCover), (2, Made::NotchInBaseAndCover)]);
        // notches that overlap are one as well
        assert_eq!(pair(-3.0).merged, [(Wall::Back, vec![1, 2])]);
    }

    #[test]
    fn a_chain_of_three_is_one_notch_whatever_the_order() {
        let spec = case();
        let a = on(1, Wall::Back, Shape::Rectangle, 15.0, 8.0, 0.0, 4.0);
        let b = on(2, Wall::Back, Shape::Rounded, 26.0, 8.0, 0.0, 12.0);
        let c = on(3, Wall::Back, Shape::Rectangle, 37.0, 8.0, 0.0, 6.0);
        let far = on(4, Wall::Back, Shape::Rectangle, 50.0, 8.0, 0.0, 6.0);
        for order in [[a, b, c, far], [c, far, a, b], [far, c, b, a]] {
            let plan = spec.openings_plan(&order).unwrap();
            // 1 to 3 chain through legs of 3; 4 stands 5 from them
            assert_eq!(plan.merged, [(Wall::Back, vec![1, 2, 3])]);
            // each notch in the cover, and under it the base's lip
            let cover: Vec<&Cut> = plan.cuts.iter().filter(|c| c.part == Part::Cover).collect();
            assert_eq!(cover.len(), 2);
            assert_eq!(plan.cuts.len(), 4);
            let notch = cover[0];
            assert_eq!((notch.u0, notch.u1, notch.v1), (11.0, 41.0, 12.0));
            // the tallest one's rounding
            assert_eq!(notch.form, Form::Notch { round: 1.0 });
            assert_eq!(cover[1].openings, [4]);
        }
        // the order of `made` is the order given
        let plan = spec.openings_plan(&[far, c, b, a]).unwrap();
        assert_eq!(plan.made.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [4, 3, 2, 1]);
    }

    #[test]
    fn a_hole_beside_a_notch_joins_it_and_two_close_holes_are_one() {
        let spec = case();
        // a hole 3 from a notch: the leg between them would hang from above only
        let notch = on(1, Wall::Back, Shape::Rectangle, 20.0, 10.0, 0.0, 5.0);
        let hole = on(2, Wall::Back, Shape::Rectangle, 33.0, 10.0, 6.0, 5.0);
        let plan = spec.openings_plan(&[notch, hole]).unwrap();
        assert_eq!(plan.merged, [(Wall::Back, vec![1, 2])]);
        assert_eq!((plan.cuts[0].u0, plan.cuts[0].u1, plan.cuts[0].v1), (15.0, 38.0, 11.0));
        assert_eq!(plan.made[1], (2, Made::NotchInCoverAndLip));
        // a hole a leg's width or more above the notch's top stays a hole of its own
        let high = on(2, Wall::Back, Shape::Rectangle, 33.0, 10.0, 9.0, 4.0);
        let plan = spec.openings_plan(&[notch, high]).unwrap();
        assert!(plan.merged.is_empty());
        assert_eq!(plan.made[1], (2, Made::Hole));
        let high = on(2, Wall::Back, Shape::Rectangle, 33.0, 10.0, 8.99, 4.0);
        assert_eq!(spec.openings_plan(&[notch, high]).unwrap().merged, [(Wall::Back, vec![1, 2])]);
        // two holes side by side with 1.19 between them: one rectangular hole
        let left = on(1, Wall::Back, Shape::Round, 20.0, 6.0, 5.0, 6.0);
        let right = on(2, Wall::Back, Shape::Round, 27.19, 6.0, 5.0, 6.0);
        let plan = spec.openings_plan(&[left, right]).unwrap();
        assert_eq!(plan.merged, [(Wall::Back, vec![1, 2])]);
        assert_eq!(plan.cuts[0].form, Form::Hole { radius: 0.0 });
        assert_eq!(
            plan.notes,
            ["Openings 1 and 2 on the Back wall are cut as one hole 13.19 mm wide: less than 1.2 mm of wall would stand between them."]
        );
        // with 1.2 between them they stay two round holes
        let right = on(2, Wall::Back, Shape::Round, 27.2, 6.0, 5.0, 6.0);
        let plan = spec.openings_plan(&[left, right]).unwrap();
        assert!(plan.merged.is_empty());
        assert_eq!(plan.cuts[1].form, Form::Hole { radius: 3.0 });
        // one above the other with a strip between: two holes
        let upper = on(2, Wall::Back, Shape::Rectangle, 20.0, 6.0, 12.2, 2.0);
        assert!(spec.openings_plan(&[left, upper]).unwrap().merged.is_empty());
        // openings on different walls never meet
        let other = on(2, Wall::Front, Shape::Rectangle, 30.0, 10.0, 0.0, 5.0);
        assert!(spec.openings_plan(&[notch, other]).unwrap().merged.is_empty());
    }

    /// The Pi 4's openings come out as in the trial: USB-C and both micro-HDMI one notch 41.3
    /// wide, the audio jack a notch of its own (a leg of 4.5), both USB stacks and Ethernet one
    /// notch (53 wide with the 15.5 mm openings the maker's DXF asks for), the card slot a
    /// notch in the base.
    #[test]
    fn the_pi_4_s_openings() {
        let spec = pi();
        let plan = spec.openings_plan(&pi_openings()).unwrap();
        assert_eq!(plan.merged, [(Wall::Front, vec![1, 2, 3]), (Wall::Right, vec![5, 6, 7])]);
        let seen: Vec<(Part, Wall, f64, f64, f64, f64)> = plan.cuts.iter().map(|c| (c.part, c.wall, c.u0, c.u1, c.v0, c.v1)).collect();
        assert_eq!(
            seen,
            [
                (Part::Cover, Wall::Front, 4.7, 46.0, 0.0, 5.5),
                (Part::Base, Wall::Front, 4.7, 46.0, -2.5, 0.0),
                (Part::Cover, Wall::Front, 50.5, 57.5, 0.0, 6.5),
                (Part::Base, Wall::Front, 50.5, 57.5, -0.5, 0.0),
                (Part::Base, Wall::Left, 21.0, 35.0, -5.6, 0.0),
                (Part::Cover, Wall::Right, 1.25, 54.25, 0.0, 16.5),
                (Part::Base, Wall::Right, 1.25, 54.25, -0.5, 0.0),
            ]
        );
        // the audio jack's round opening is a slot with a round top
        assert_eq!(plan.cuts[2].form, Form::Notch { round: 3.5 });
        assert_eq!(plan.made[3], (4, Made::NotchInBaseAndCover));
        assert_eq!(plan.made[7], (8, Made::NotchInBase));
        assert_eq!(
            plan.notes,
            [
                "Openings 1, 2 and 3 on the Front wall are cut as one notch 41.3 mm wide: the legs of wall between them would be under 4 mm.",
                "A screw column stands 1.75 mm behind openings 1, 2 and 3 on the Front wall, from 4.7 to 6.25 mm along it: what passes through there must clear it.",
                "Openings 5, 6 and 7 on the Right wall are cut as one notch 53 mm wide: the legs of wall between them would be under 4 mm.",
                "The notch of openings 5, 6 and 7 leaves only the corner legs of the Right wall beside it: the wall over it hangs from the strip under the top.",
            ]
        );
        // 14 solids in all
        assert_eq!(plan.cuts.iter().map(|c| spec.tools(c).len()).sum::<usize>(), 14);
    }

    #[test]
    fn what_a_cut_removes() {
        let spec = case();
        // a closed rounded hole 10 x 5, radius 1, through a wall of 2
        let plan = spec.openings_plan(&[on(1, Wall::Back, Shape::Rounded, 30.0, 10.0, 5.0, 5.0)]).unwrap();
        assert!((plan.cover_removed - 2.0 * (50.0 - (4.0 - PI))).abs() < 1e-9);
        assert_eq!(plan.base_removed, 0.0);
        // a notch 10 wide from 1 under the split to 6 above, upper corners 1: the wall over 6
        // less the groove (1.1 x 1.8) that was open already; in the base 1 of wall and the lip
        let plan = spec.openings_plan(&[on(1, Wall::Back, Shape::Rounded, 30.0, 10.0, -1.0, 7.0)]).unwrap();
        assert!((plan.cover_removed - (2.0 * (60.0 - (2.0 - PI / 2.0)) - 1.1 * 1.8 * 10.0)).abs() < 1e-9);
        assert!((plan.base_removed - (2.0 * 10.0 * 1.0 + 0.9 * 1.5 * 10.0)).abs() < 1e-9);
        // a round hole of 6 through the top of 2
        let plan = spec.openings_plan(&[top(1, Shape::Round, 40.0, 28.0, 6.0, 6.0)]).unwrap();
        assert!((plan.cover_removed - 2.0 * PI * 9.0).abs() < 1e-9);
    }

    #[test]
    fn the_solids_of_each_shape() {
        let spec = case();
        let tools = |o: Opening| {
            let plan = spec.openings_plan(&[o]).unwrap();
            plan.cuts.iter().map(|c| spec.tools(c)).collect::<Vec<_>>()
        };
        let count = |tools: &[Tool]| (tools.iter().filter(|t| matches!(t, Tool::Box { .. })).count(), tools.len());
        // closed holes: rectangle one box; round one cylinder; slot a box and two cylinders;
        // rounded two boxes that cross and four cylinders
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Rectangle, 30.0, 10.0, 5.0, 5.0))[0]), (1, 1));
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Round, 30.0, 6.0, 5.0, 6.0))[0]), (0, 1));
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Slot, 30.0, 10.0, 5.0, 4.0))[0]), (1, 3));
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Slot, 30.0, 4.0, 5.0, 8.0))[0]), (1, 3));
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Rounded, 30.0, 10.0, 5.0, 5.0))[0]), (2, 6));
        // a round hole on the Back wall: a cylinder along Y from just inside the wall to outside it
        assert_eq!(
            tools(on(1, Wall::Back, Shape::Round, 30.0, 6.0, 5.0, 6.0))[0],
            [Tool::Cylinder { axis: 'Y', base: [33.0, 59.95, 16.6], diameter: 6.0, length: 2.55 }]
        );
        // notches in the cover: square one box from below its edge; round-topped a box and a
        // cylinder; rounded two boxes and two cylinders. In the base always one box, to above the lip
        let both = tools(on(1, Wall::Back, Shape::Rectangle, 30.0, 10.0, -1.0, 7.0));
        assert_eq!(both[0], [Tool::Box { min: [28.0, 59.95, 7.6], max: [38.0, 62.5, 14.6] }]);
        assert_eq!(both[1], [Tool::Box { min: [28.0, 59.95, 7.6], max: [38.0, 62.5, 10.6] }]);
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Round, 30.0, 6.0, 0.0, 6.0))[0]), (1, 2));
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Rounded, 30.0, 10.0, 0.0, 7.0))[0]), (2, 4));
        // a notch too low for its rounding above the groove is square
        assert_eq!(count(&tools(on(1, Wall::Back, Shape::Rounded, 30.0, 10.0, 0.0, 2.5))[0]), (1, 1));
        // through the top: from just under the ceiling to above the top
        assert_eq!(
            tools(top(1, Shape::Rectangle, 40.0, 28.0, 10.0, 4.0))[0],
            [Tool::Box { min: [38.0, 29.0, 24.55], max: [48.0, 33.0, 27.1] }]
        );
        assert_eq!(
            tools(top(1, Shape::Round, 40.0, 28.0, 6.0, 6.0))[0],
            [Tool::Cylinder { axis: 'Z', base: [43.0, 31.0, 24.55], diameter: 6.0, length: 2.55 }]
        );
        // on the Left wall the cylinders lie along X
        assert!(matches!(tools(on(1, Wall::Left, Shape::Round, 28.0, 6.0, 5.0, 6.0))[0][0], Tool::Cylinder { axis: 'X', .. }));
    }

    // ---- refusals --------------------------------------------------------------------------

    #[test]
    fn an_opening_stays_on_its_wall_with_a_corner_leg() {
        let spec = case();
        // wall 2, clearance 1, inside radius 1: an opening may reach from 0 to 85 along Front
        let at = |position: f64, width: f64| [on(1, Wall::Front, Shape::Rectangle, position, width, 5.0, 4.0)];
        assert!(spec.openings_plan(&at(30.0, 10.0)).is_ok());
        assert_eq!(
            message(&spec, &at(4.0, 10.0)),
            "Opening 1 on the Front wall: Position along the wall 4 mm leaves a corner leg under 3 mm or runs off the wall: use 8.52 to 53.73 mm, or 69.27 to 79.98 mm."
        );
        assert_eq!(
            message(&spec, &at(81.0, 10.0)),
            "Opening 1 on the Front wall: Position along the wall 81 mm leaves a corner leg under 3 mm or runs off the wall: use 8.52 to 53.73 mm, or 69.27 to 79.98 mm."
        );
        assert_eq!(
            message(&spec, &at(40.0, 85.01)),
            "Opening 1 on the Front wall: Width 85.01 mm is too large for the wall between its corner legs: use 1 to 84.96 mm."
        );
        // on the short walls the span is the board's width
        assert_eq!(
            message(&spec, &[on(1, Wall::Left, Shape::Rectangle, 54.0, 10.0, 5.0, 4.0)]),
            "Opening 1 on the Left wall: Position along the wall 54 mm leaves a corner leg under 3 mm or runs off the wall: use 8.52 to 47.48 mm."
        );
        // square corners in a thin wall: the leg is measured to the outside, 3 - 1.8 from the inside
        let thin = case().with(&WALL, 1.8).with(&CORNER_RADIUS, 0.0);
        // (0.02 short of each corner's limit, EDGE_CLEAR)
        assert!(thin.openings_plan(&[on(1, Wall::Right, Shape::Rectangle, 28.0, 55.56, 5.0, 4.0)]).is_ok());
        assert!(thin.openings_plan(&[on(1, Wall::Right, Shape::Rectangle, 28.0, 55.58, 5.0, 4.0)]).is_err());
    }

    #[test]
    fn an_opening_stays_between_the_floor_and_the_top() {
        let spec = case();
        // the floor's upper side is 6.6 under the board's top (board 1.6, standoff 5)
        assert!(spec.openings_plan(&[on(1, Wall::Left, Shape::Rectangle, 28.0, 10.0, -6.6, 3.0)]).is_ok());
        assert_eq!(
            message(&spec, &[on(1, Wall::Left, Shape::Rectangle, 28.0, 10.0, -6.61, 3.0)]),
            "Opening 1 on the Left wall: Lower edge above the board -6.61 mm is below the floor's upper side: use -6.6 mm or more."
        );
        // 16 above the board less a strip of 1.5 over a notch: a notch may reach 14.5
        assert!(spec.openings_plan(&[on(1, Wall::Left, Shape::Rectangle, 28.0, 10.0, 0.0, 14.5)]).is_ok());
        assert_eq!(
            message(&spec, &[on(1, Wall::Left, Shape::Rectangle, 28.0, 10.0, 0.0, 14.51)]),
            "Opening 1 on the Left wall: Height 14.51 mm with its lower edge 0 mm above the board leaves less than 1.5 mm of wall under the cover's top: use a height of at most 14.5 mm, or a Room above the board of at least 16.01 mm."
        );
        assert_eq!(
            message(&spec, &[on(1, Wall::Right, Shape::Rectangle, 28.0, 10.0, -0.5, 17.0)]),
            "Opening 1 on the Right wall: Height 17 mm with its lower edge -0.5 mm above the board leaves less than 1.5 mm of wall under the cover's top: use a height of at most 15 mm, or a Room above the board of at least 18 mm."
        );
        assert!(case().with(&ROOM_ABOVE, 18.0).openings_plan(&[on(1, Wall::Right, Shape::Rectangle, 28.0, 10.0, -0.5, 17.0)]).is_ok());
        // a closed hole needs a strip of 1.2 only: it may reach 14.8
        assert!(spec.openings_plan(&[on(1, Wall::Left, Shape::Rectangle, 28.0, 10.0, 4.0, 10.8)]).is_ok());
        assert_eq!(
            message(&spec, &[on(1, Wall::Right, Shape::Rectangle, 28.0, 10.0, 14.5, 2.0)]),
            "Opening 1 on the Right wall: Height 2 mm with its lower edge 14.5 mm above the board leaves less than 1.2 mm of wall under the cover's top: use a Room above the board of at least 17.7 mm."
        );
        // a hole taken into a notch must keep the notch's strip
        let pair = [on(1, Wall::Back, Shape::Rectangle, 20.0, 10.0, 0.0, 10.0), on(2, Wall::Back, Shape::Rectangle, 33.0, 10.0, 5.0, 9.8)];
        assert_eq!(
            message(&spec, &pair),
            "Openings 1 and 2 on the Back wall, cut as one notch from 15 to 38 mm, would leave less than 1.5 mm of wall over the notch, under the cover's top: use a Room above the board of at least 16.3 mm, or move them 4 mm or more apart."
        );
    }

    #[test]
    fn a_cut_does_not_go_through_what_holds_a_column() {
        let spec = case();
        // Front: the corner block joins the wall from -1 to 3.5 (two boxes, from -0.75), the
        // far hole's web from 58.75 to 64.25
        assert_eq!(
            message(&spec, &[on(1, Wall::Front, Shape::Rectangle, 60.0, 10.0, 0.0, 5.0)]),
            "Opening 1 on the Front wall would cut the web that holds a screw column (it joins the wall from 58.75 to 64.25 mm): use a position along the wall of 8.52 to 53.73 mm, or 69.27 to 79.98 mm."
        );
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 53.73, 10.0, 0.0, 5.0)]).is_ok());
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 69.27, 10.0, 0.0, 5.0)]).is_ok());
        // a cut that would end on the web's side is kept 0.02 off it
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 53.75, 10.0, 0.0, 5.0)]).is_err());
        assert_eq!(
            message(&spec, &[on(1, Wall::Left, Shape::Rectangle, 7.0, 10.0, 5.0, 5.0)]),
            "Opening 1 on the Left wall would cut the corner block that holds a screw column (it joins the wall from -0.75 to 3.5 mm): use a position along the wall of 8.52 to 47.48 mm."
        );
        // an opening that ends under the blocks (they start 1.8 above the split) is free
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 60.0, 10.0, -3.0, 4.8)]).is_ok());
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 60.0, 10.0, -3.0, 4.81)]).is_err());
        // the far wall of the default case holds nothing: its columns are held by the side walls
        assert!(spec.openings_plan(&[on(1, Wall::Right, Shape::Rectangle, 28.0, 50.0, 0.0, 5.0)]).is_ok());
        // a merged notch that reaches the web
        let pair = [on(1, Wall::Front, Shape::Rectangle, 45.0, 10.0, 0.0, 5.0), on(2, Wall::Front, Shape::Rectangle, 56.0, 6.0, 0.0, 5.0)];
        assert!(spec.openings_plan(&pair[..1]).is_ok());
        assert_eq!(
            message(&spec, &pair),
            "Openings 1 and 2 on the Front wall, cut as one notch from 40 to 59 mm, would cut the web that holds a screw column (it joins the wall from 58.75 to 64.25 mm): move them away from it, or 4 mm or more apart."
        );
    }

    #[test]
    fn a_cut_does_not_go_into_a_standoff_that_touches_the_wall() {
        // holes 2 from the board's edge: the standoffs touch the walls, from -1 to 5 along them
        let spec = case()
            .with(&HOLE_OFFSET_ALONG, 2.0)
            .with(&HOLE_OFFSET_ACROSS, 2.0)
            .with(&HOLE_SPACING_ALONG, 81.0)
            .with(&HOLE_SPACING_ACROSS, 52.0);
        // (the corner block is in the way of anything above the groove there, so: under the board)
        assert_eq!(
            message(&spec, &[on(1, Wall::Front, Shape::Rectangle, 6.0, 4.0, -4.0, 2.0)]),
            "Opening 1 on the Front wall would cut the standoff that touches the wall from -1 to 5 mm: use a position along the wall of 7.02 to 77.98 mm, or a lower edge of -1.6 mm or more above the board."
        );
        assert!(spec.openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 7.02, 4.0, -4.0, 2.0)]).is_ok());
        // the default's standoffs stand 1.5 from the walls: nothing to cut
        assert!(case().openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 6.0, 4.0, -4.0, 2.0)]).is_ok());
    }

    #[test]
    fn a_top_opening_keeps_clear_of_walls_and_columns() {
        let spec = case();
        assert!(spec.openings_plan(&[top(1, Shape::Slot, 30.0, 30.0, 20.0, 2.0)]).is_ok());
        assert_eq!(
            message(&spec, &[top(1, Shape::Rectangle, 2.0, 30.0, 10.0, 4.0)]),
            "Opening 1 on the Top: Position along the wall 2 mm puts it less than 1.2 mm from a wall's inside or off the top: use 5.22 to 79.78 mm."
        );
        assert_eq!(
            message(&spec, &[top(1, Shape::Rectangle, 30.0, 55.0, 10.0, 4.0)]),
            "Opening 1 on the Top: Position across the top 55 mm puts it less than 1.2 mm from a wall's inside or off the top: use 2.22 to 53.78 mm."
        );
        assert_eq!(
            message(&spec, &[top(1, Shape::Rectangle, 30.0, 28.0, 10.0, 57.0)]),
            "Opening 1 on the Top: Height 57 mm is too large for the top between its walls: use a height of at most 55.56 mm."
        );
        // over the far column at 61.5, 3.5 and its web
        assert_eq!(
            message(&spec, &[top(1, Shape::Rectangle, 60.0, 8.0, 10.0, 4.0)]),
            "Opening 1 on the Top is over a screw column or what holds it, which is joined to the top from 58.75 to 64.25 mm along and 0.75 to 6.25 mm across: use a position along the wall of 11.27 to 53.73 mm, or 69.27 to 79.78 mm."
        );
        assert!(spec.openings_plan(&[top(1, Shape::Rectangle, 60.0, 8.5, 10.0, 4.0)]).is_ok());
        // two that overlap
        assert_eq!(
            message(&spec, &[top(1, Shape::Rectangle, 30.0, 30.0, 10.0, 4.0), top(2, Shape::Round, 34.0, 31.0, 4.0, 4.0)]),
            "Opening 2 on the Top overlaps opening 1: use a position along the wall of 2.22 to 23 mm, or 37 to 82.78 mm, or make the two one opening."
        );
        // seven vent slots side by side are seven cuts
        let vents: Vec<Opening> = (0..7).map(|i| top(i + 1, Shape::Slot, 20.0 + 3.5 * i as f64, 32.5, 1.5, 20.0)).collect();
        let plan = spec.openings_plan(&vents).unwrap();
        assert_eq!(plan.cuts.len(), 7);
        assert!(plan.merged.is_empty());
        assert_eq!(plan.made[0], (1, Made::TopHole));
    }

    #[test]
    fn a_case_takes_twenty_openings() {
        let spec = case().with(&BOARD_LENGTH, 200.0).with(&HOLE_SPACING_ALONG, 190.0).with(&HOLE_OFFSET_ALONG, 5.0);
        let many =
            |n: u32| (0..n).map(|i| on(i + 1, Wall::Back, Shape::Rectangle, 15.0 + 8.0 * i as f64, 4.0, 5.0, 4.0)).collect::<Vec<_>>();
        assert_eq!(spec.openings_plan(&many(20)).unwrap().cuts.len(), 20);
        assert_eq!(message(&spec, &many(21)), "A case takes at most 20 openings; this would be number 21: remove one first.");
    }

    #[test]
    fn a_column_behind_an_opening_is_noted_not_refused() {
        // the default's near column on Front stands from 0.75 to 6.25, 1.75 behind the wall;
        // its block joins the wall up to 3.5
        let plan = case().openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 9.0, 10.0, 0.0, 5.0)]).unwrap();
        assert_eq!(
            plan.notes,
            ["A screw column stands 1.75 mm behind opening 1 on the Front wall, from 4 to 6.25 mm along it: what passes through there must clear it."]
        );
        // an opening that ends under the column's foot has nothing behind it
        assert!(case().openings_plan(&[on(1, Wall::Front, Shape::Rectangle, 9.0, 10.0, -3.0, 3.2)]).unwrap().notes.is_empty());
    }
}
