//! A case: its specification, every size that follows, and the rules that refuse it.
//!
//! The case is split low. The BASE is the floor, a standoff under each of the board's four
//! mounting holes, and a rim as high as the board's top surface with a lip on it. The COVER is
//! the four walls and the top, with a groove for the lip and a screw column over each hole,
//! fused to the cover's walls. A screw goes up through floor, standoff and board into the column.
//!
//! Where a case stands: its outside corner at Position X, Y, its underside on z = 0. The board's
//! corner is then a wall and the clearance further in, the board's length along X.

use crate::field::{self, radius_range, range_text, Field, FIELDS};
use crate::place::Footprint;
use crate::screw::{Screw, ScrewSizes};
use crate::{hundredths, rounded, shown, step_down, step_up, Refusal};
use std::f64::consts::PI;

/// How high the lip on the base's rim stands (the trial case's 1.5 mm).
pub const LIP_HEIGHT: f64 = 1.5;
/// How deep the groove in the cover's rim is: the lip and 0.3 mm of air above it. plastic.lip
/// makes a groove `height + gap` deep (measured: asked 1.8 with gap 0.2, the groove took 2.0 off
/// the wall), so the height asked for is this less the gap.
pub const GROOVE_DEPTH: f64 = LIP_HEIGHT + 0.3;
/// The thinnest the lip, and the cover's wall beside the groove, may be: two lines of a 0.4 mm
/// nozzle. A printing rule: SolidCraft made a lip in a wall of 0.5 mm without complaint.
pub const THINNEST: f64 = 0.8;
/// How far above the board a screw column ends.
pub const FOOT_GAP: f64 = 0.2;
/// The deepest pilot hole, from the column's foot.
pub const DEEPEST_PILOT: f64 = 10.0;
/// How much of the column a pilot hole leaves under the ceiling, so that it never reaches into
/// the top (the review found a pilot as long as its column 0.406 mm into the top).
pub const PILOT_ROOF: f64 = 0.5;
/// How far from a wall's inside a mounting hole may be for its column to be held by that wall.
/// A design rule, not a limit of SolidCraft (which joins a web of any length): a web is as thick
/// as its column, and at 10 mm it is about two columns long.
pub const REACH: f64 = 10.0;
/// How far inside the cover's outside a web's corner must stay where the wall is round.
const WEB_COVER: f64 = 0.4;

/// A rectangle on the ground, in world millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

/// What holds a screw column to the cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Both walls of the corner are within reach: a block fills the corner up to the column.
    CornerBlock,
    /// A web as thick as the column to the wall that runs along the board's width (at an end
    /// of its length).
    WebToEndWall,
    /// A web as thick as the column to the wall that runs along the board's length.
    WebToSideWall,
}

/// One mounting hole as the rules see it, in the frame of its own corner: the origin at the
/// inside corner of the walls, both axes pointing into the case.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// True for the two holes at the far end of the length, and of the width.
    pub far_along: bool,
    pub far_across: bool,
    /// The hole's distance from the end wall's inside (along the length) and from the side
    /// wall's inside (across the width).
    pub along: f64,
    pub across: f64,
}

/// A case as asked for: the number fields' values in [`FIELDS`]' order, and the board screw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaseSpec {
    pub values: [f64; FIELDS.len()],
    pub screw: Screw,
    /// The screw's sizes the case was made with, when they are not the table's of today: a
    /// stored case keeps the sizes it was built with, so that a change to the table does not
    /// change a case that is built again. None: the table's.
    pub sizes: Option<ScrewSizes>,
}

impl Default for CaseSpec {
    fn default() -> Self {
        CaseSpec { values: FIELDS.map(|f| f.default), screw: Screw::DEFAULT, sizes: None }
    }
}

macro_rules! getters {
    ($($name:ident => $field:ident),* $(,)?) => {
        $(pub fn $name(&self) -> f64 { self.values[field::$field.index] })*
    };
}

/// The area of a rectangle with its four corners rounded.
fn rounded_area(length: f64, width: f64, radius: f64) -> f64 {
    length * width - (4.0 - PI) * radius * radius
}

/// How far inside a rounded corner a point is: the corner's two sides run along the axes from
/// the origin, rounded with `radius`. Negative outside.
fn inside_corner(x: f64, y: f64, radius: f64) -> f64 {
    if x < radius && y < radius {
        radius - (radius - x).hypot(radius - y)
    } else {
        x.min(y)
    }
}

/// The area of wall inside the box from the origin to (x, y) at an inside corner rounded with
/// `radius` (the corner's sides along the axes): the part of the box outside the round.
fn wall_in_box(x: f64, y: f64, radius: f64) -> f64 {
    if radius <= 0.0 {
        return 0.0;
    }
    // seen from the round's centre: u and v run from the centre towards the walls
    let (u0, v0) = ((radius - x).max(0.0), (radius - y).max(0.0));
    let u1 = (radius * radius - v0 * v0).max(0.0).sqrt();
    let square = (radius - u0) * (radius - v0);
    if u1 <= u0 {
        return square;
    }
    let under_arc = |u: f64| (u * (radius * radius - u * u).max(0.0).sqrt() + radius * radius * (u / radius).min(1.0).asin()) / 2.0;
    square - ((under_arc(u1) - under_arc(u0)) - v0 * (u1 - u0))
}

impl CaseSpec {
    getters! {
        board_length => BOARD_LENGTH, board_width => BOARD_WIDTH, board_thickness => BOARD_THICKNESS,
        hole_spacing_along => HOLE_SPACING_ALONG, hole_spacing_across => HOLE_SPACING_ACROSS,
        hole_offset_along => HOLE_OFFSET_ALONG, hole_offset_across => HOLE_OFFSET_ACROSS,
        standoff_height => STANDOFF_HEIGHT, room_above => ROOM_ABOVE, clearance => CLEARANCE,
        wall => WALL, floor => FLOOR, top => TOP, corner_radius => CORNER_RADIUS, joint_gap => JOINT_GAP,
        pos_x => POS_X, pos_y => POS_Y,
    }

    /// The screw's sizes this case is built with: the ones it was made with, else the table's.
    pub fn screw_sizes(&self) -> ScrewSizes {
        self.sizes.unwrap_or_else(|| self.screw.sizes())
    }

    /// How deep the 90 degree countersink goes: half of what it widens the hole by.
    pub fn countersink_depth(&self) -> f64 {
        let s = self.screw_sizes();
        (s.countersink - s.clearance) / 2.0
    }

    pub fn value(&self, field: &Field) -> f64 {
        self.values[field.index]
    }

    /// The case with one field given another value.
    pub fn with(mut self, field: &Field, value: f64) -> CaseSpec {
        self.values[field.index] = value;
        self
    }

    // ---- sizes -------------------------------------------------------------------------

    pub fn inside_length(&self) -> f64 {
        self.board_length() + 2.0 * self.clearance()
    }

    pub fn inside_width(&self) -> f64 {
        self.board_width() + 2.0 * self.clearance()
    }

    pub fn outside_length(&self) -> f64 {
        self.inside_length() + 2.0 * self.wall()
    }

    pub fn outside_width(&self) -> f64 {
        self.inside_width() + 2.0 * self.wall()
    }

    /// The height where base and cover meet: the board's top surface.
    pub fn split(&self) -> f64 {
        self.floor() + self.standoff_height() + self.board_thickness()
    }

    /// The underside of the cover's top.
    pub fn ceiling(&self) -> f64 {
        self.split() + self.room_above()
    }

    pub fn outside_height(&self) -> f64 {
        self.ceiling() + self.top()
    }

    /// The radius of the inside corners: a wall less than the outside's, or sharp.
    pub fn inside_corner_radius(&self) -> f64 {
        (self.corner_radius() - self.wall()).max(0.0)
    }

    /// The lip's width: half of the wall that the gap leaves, the other half being the cover's
    /// wall beside the groove.
    pub fn lip_width(&self) -> f64 {
        (self.wall() - self.joint_gap()) / 2.0
    }

    /// Where the column ends above the board, and how long it is from there to the ceiling.
    pub fn column_foot(&self) -> f64 {
        self.split() + FOOT_GAP
    }

    pub fn column_length(&self) -> f64 {
        self.room_above() - FOOT_GAP
    }

    pub fn pilot_depth(&self) -> f64 {
        (self.column_length() - PILOT_ROOF).min(DEEPEST_PILOT)
    }

    /// Where the webs and corner blocks start: above the groove, so that none stands beside
    /// the base's lip. (In the trial a block beside the lip overlapped its round corner, and a
    /// web beside it took the joint's play away.)
    pub fn web_bottom(&self) -> f64 {
        self.split() + GROOVE_DEPTH
    }

    /// The outside on the ground.
    pub fn footprint(&self) -> Footprint {
        Footprint { x0: self.pos_x(), y0: self.pos_y(), x1: self.pos_x() + self.outside_length(), y1: self.pos_y() + self.outside_width() }
    }

    /// The board's corner in the world.
    pub fn board_corner(&self) -> (f64, f64) {
        (self.pos_x() + self.wall() + self.clearance(), self.pos_y() + self.wall() + self.clearance())
    }

    /// The first mounting hole in the world; the others are a spacing further along and across.
    pub fn first_hole(&self) -> (f64, f64) {
        let (x, y) = self.board_corner();
        (x + self.hole_offset_along(), y + self.hole_offset_across())
    }

    /// The middle of the hole pattern: a point of floor and top that no hole or column is on.
    pub fn pattern_middle(&self) -> (f64, f64) {
        let (x, y) = self.first_hole();
        (x + self.hole_spacing_along() / 2.0, y + self.hole_spacing_across() / 2.0)
    }

    /// The component's name: `c1 Case 91 x 62 x 26.6`.
    pub fn name(&self, id: &str) -> String {
        format!("{id} Case {} x {} x {}", shown(self.outside_length()), shown(self.outside_width()), shown(self.outside_height()))
    }

    // ---- the holes and what holds their columns --------------------------------------------

    /// The four mounting holes, each in the frame of its own corner.
    pub fn corners(&self) -> [Corner; 4] {
        let c = self.clearance();
        let along = [self.hole_offset_along() + c, self.board_length() - self.hole_offset_along() - self.hole_spacing_along() + c];
        let across = [self.hole_offset_across() + c, self.board_width() - self.hole_offset_across() - self.hole_spacing_across() + c];
        let corner = |far_along: bool, far_across: bool| Corner {
            far_along,
            far_across,
            along: along[far_along as usize],
            across: across[far_across as usize],
        };
        [corner(false, false), corner(true, false), corner(false, true), corner(true, true)]
    }

    /// What holds a hole's column, or nothing when no wall is within reach (which is refused).
    pub fn hold(&self, corner: &Corner) -> Option<Hold> {
        let reach = REACH + 1e-9;
        match (corner.along <= reach, corner.across <= reach) {
            (true, true) => Some(Hold::CornerBlock),
            (true, false) => Some(Hold::WebToEndWall),
            (false, true) => Some(Hold::WebToSideWall),
            (false, false) => None,
        }
    }

    /// How much of a corner block is left out at the very corner where the inside is round:
    /// a square of this side, which lies wholly in the wall. The block is then two boxes, each
    /// reaching one wall beside the square, so that no box corner comes near the outside.
    fn corner_cut(&self) -> f64 {
        0.25 * self.inside_corner_radius()
    }

    /// The boxes of one hole's hold, in its corner's frame: (along from, to, across from, to).
    pub(crate) fn hold_boxes(&self, corner: &Corner) -> Vec<[f64; 4]> {
        let half = self.screw_sizes().column / 2.0;
        let cut = self.corner_cut();
        match self.hold(corner) {
            Some(Hold::CornerBlock) if cut > 0.0 => {
                vec![[0.0, corner.along, cut, corner.across], [cut, corner.along, 0.0, corner.across]]
            }
            Some(Hold::CornerBlock) => vec![[0.0, corner.along, 0.0, corner.across]],
            Some(Hold::WebToEndWall) => vec![[0.0, corner.along, corner.across - half, corner.across + half]],
            Some(Hold::WebToSideWall) => vec![[corner.along - half, corner.along + half, 0.0, corner.across]],
            None => Vec::new(),
        }
    }

    /// The webs and corner blocks as boxes in the world, from [`CaseSpec::web_bottom`] to the
    /// ceiling.
    pub fn hold_rects(&self) -> Vec<Rect> {
        let place = self.footprint();
        let wall = self.wall();
        let mut rects = Vec::new();
        for corner in self.corners() {
            for [a0, a1, b0, b1] in self.hold_boxes(&corner) {
                let (x0, x1) = if corner.far_along {
                    (place.x1 - wall - a1, place.x1 - wall - a0)
                } else {
                    (place.x0 + wall + a0, place.x0 + wall + a1)
                };
                let (y0, y1) = if corner.far_across {
                    (place.y1 - wall - b1, place.y1 - wall - b0)
                } else {
                    (place.y0 + wall + b0, place.y0 + wall + b1)
                };
                rects.push(Rect { x0, x1, y0, y1 });
            }
        }
        rects
    }

    // ---- volumes ---------------------------------------------------------------------------

    /// The area between the inside outline and the same outline moved `width` into the wall:
    /// what a lip or groove of that width covers. A round inside corner stays round; a sharp
    /// one stays sharp (both measured on SolidCraft's plastic.lip).
    fn band_area(&self, width: f64) -> f64 {
        let radius = self.inside_corner_radius();
        let grown = if radius > 0.0 { radius + width } else { 0.0 };
        rounded_area(self.inside_length() + 2.0 * width, self.inside_width() + 2.0 * width, grown)
            - rounded_area(self.inside_length(), self.inside_width(), radius)
    }

    /// The base's volume in mm³, as SolidCraft measures the built body (the plugin's cases hold
    /// the build to it). It counts on what the rules ensure: standoffs that stand clear of the
    /// walls, a countersink no deeper than the floor.
    pub fn base_volume(&self) -> f64 {
        let screw = self.screw_sizes();
        let outside = rounded_area(self.outside_length(), self.outside_width(), self.corner_radius());
        let inside = rounded_area(self.inside_length(), self.inside_width(), self.inside_corner_radius());
        let circle = |d: f64| PI * d * d / 4.0;
        // what the countersink's cone takes beyond the plain hole
        let (depth, wide, narrow) = (self.countersink_depth(), screw.countersink / 2.0, screw.clearance / 2.0);
        let cone = PI * depth / 3.0 * (wide * wide + wide * narrow + narrow * narrow) - PI * narrow * narrow * depth;
        outside * self.floor()
            + (outside - inside) * (self.standoff_height() + self.board_thickness())
            + self.band_area(self.lip_width()) * LIP_HEIGHT
            + 4.0 * (circle(screw.standoff) - circle(screw.clearance)) * self.standoff_height()
            - 4.0 * circle(screw.clearance) * self.floor()
            - 4.0 * cone
    }

    /// The cover's volume in mm³, as SolidCraft measures the built body.
    pub fn cover_volume(&self) -> f64 {
        let screw = self.screw_sizes();
        let outside = rounded_area(self.outside_length(), self.outside_width(), self.corner_radius());
        let inside = rounded_area(self.inside_length(), self.inside_width(), self.inside_corner_radius());
        let circle = |d: f64| PI * d * d / 4.0;
        let radius = self.inside_corner_radius();
        let half = screw.column / 2.0;
        // each hold's area in the hollow: its boxes less the wall they stand in and less the
        // part of the column they share
        let mut holds = 0.0;
        for corner in self.corners() {
            let (a, b) = (corner.along, corner.across);
            holds += match self.hold(&corner) {
                Some(Hold::CornerBlock) => a * b - wall_in_box(a, b, radius) - circle(screw.column) / 4.0,
                Some(Hold::WebToEndWall) => {
                    screw.column * a - (wall_in_box(a, b + half, radius) - wall_in_box(a, b - half, radius)) - circle(screw.column) / 2.0
                }
                Some(Hold::WebToSideWall) => {
                    screw.column * b - (wall_in_box(a + half, b, radius) - wall_in_box(a - half, b, radius)) - circle(screw.column) / 2.0
                }
                None => 0.0,
            };
        }
        outside * self.top() + (outside - inside) * self.room_above() - self.band_area(self.lip_width() + self.joint_gap()) * GROOVE_DEPTH
            + 4.0 * circle(screw.column) * self.column_length()
            - 4.0 * circle(screw.pilot) * self.pilot_depth()
            + holds * (self.ceiling() - self.web_bottom())
    }

    // ---- rules -----------------------------------------------------------------------------

    /// The smallest distance a mounting hole may have from the board's edge: the hole lies on
    /// the board, the standoff under it does not stand in the base's wall, and the column over
    /// it clears the lip beside the wall by the joint's gap. On the step.
    ///
    /// Builds: with the hole 2 mm from the edge and clearance 1 (the standoff of an M2.5 screw,
    /// 6 across, just touching the wall) base and cover build to their calculated volumes and
    /// slide 0.2 either way; in a build with the column running into the wall's line (wall 4,
    /// radius 13.12, past the corner radius rule below) SolidCraft built without complaint and
    /// inspect.clearance found base and cover overlapping by 0.63 mm³: the column in the lip.
    pub fn nearest_hole(&self) -> f64 {
        let screw = self.screw_sizes();
        let c = self.clearance();
        step_up((screw.clearance / 2.0).max(screw.standoff / 2.0 - c).max(screw.column / 2.0 + self.joint_gap() - c))
    }

    /// Why a corner radius does not do for this case, if it does not: "outline" when the two
    /// rounds of the shorter side would meet, "board" when the round inside corners would touch
    /// the board's square corners, "columns" when a screw column, its standoff or what holds it
    /// would not fit the round corner.
    fn radius_fault(&self, radius: f64) -> Option<&'static str> {
        let spec = self.with(&field::CORNER_RADIUS, radius);
        // Half the shorter outside side: solid.fillet refuses more ("the fillet is larger than
        // the faces beside its edges allow ... the largest radius that fits is 31 mm", on a
        // 91 x 62 outline at radius 31.01; 31 builds).
        if 2 * hundredths(radius) > hundredths(spec.outside_length().min(spec.outside_width())) {
            return Some("outline");
        }
        let screw = spec.screw_sizes();
        let (wall, inner) = (spec.wall(), spec.inside_corner_radius());
        // The board's corners are taken as square (the makers' drawings give some boards round
        // corners, but no field says so yet): a round inside corner must leave them free.
        if inner > spec.squarest_inside_radius() + 1e-9 {
            return Some("board");
        }
        for corner in spec.corners() {
            // the standoff does not stand in the round wall, and the column clears the lip there
            // by the gap (see `nearest_hole`)
            let room = inside_corner(corner.along, corner.across, inner);
            if room < screw.standoff / 2.0 - 1e-9 || room < screw.column / 2.0 + spec.joint_gap() - 1e-9 {
                return Some("columns");
            }
            // no corner of a web or block comes nearer than 0.4 mm to the cover's outside: a
            // box corner that pokes through the round wall would show outside. The boxes end
            // on the walls' flat inside lines, which lie in the wall where it is round.
            for [a0, a1, b0, b1] in spec.hold_boxes(&corner) {
                for (a, b) in [(a0, b0), (a0, b1), (a1, b0)] {
                    if inside_corner(a + wall, b + wall, radius) < WEB_COVER - 1e-9 {
                        return Some("columns");
                    }
                }
            }
        }
        None
    }

    /// The largest corner radius this case takes, on the step: every radius up to it does.
    /// Found by halving: each rule only tightens as the radius grows (the round moves in on the
    /// columns, and a block's corner comes nearer the outside), which a test holds to a search
    /// of every step.
    pub fn largest_corner_radius(&self) -> f64 {
        let radius = |h: i64| h as f64 / 100.0;
        let (mut good, mut bad) = (hundredths(field::SMALLEST_RADIUS), hundredths(field::CORNER_RADIUS.max) + 1);
        if self.radius_fault(radius(good)).is_some() {
            return 0.0;
        }
        while bad - good > 1 {
            let middle = (good + bad) / 2;
            if self.radius_fault(radius(middle)).is_some() {
                bad = middle;
            } else {
                good = middle;
            }
        }
        radius(good)
    }

    /// The largest radius of the inside corners that leaves a board with square corners free:
    /// a square corner `clearance` from both walls touches the round when the round's radius is
    /// clearance x sqrt 2 / (sqrt 2 - 1), about 3.41 times the clearance.
    pub fn squarest_inside_radius(&self) -> f64 {
        self.clearance() * 2f64.sqrt() / (2f64.sqrt() - 1.0)
    }

    /// The case with every length rounded to the step (0.01 mm).
    pub fn rounded(&self) -> CaseSpec {
        CaseSpec { values: self.values.map(rounded), screw: self.screw, sizes: self.sizes }
    }

    /// The case as it is built: every length rounded to the step first, then every refusal,
    /// decided before anything is built: each field's range in the dialog's order, then the
    /// rules that tie fields together.
    pub fn settled(&self) -> Result<CaseSpec, Refusal> {
        let spec = self.rounded();
        for field in &FIELDS {
            if let Err(refusal) = field.check(spec.value(field)) {
                // Out of its own range: if the nearest value in it is refused too, by the rules
                // that tie it to the other fields, their range is the one to give (a spacing of
                // 395 on a 400 board, told 8 to 390, was refused again at 390).
                let value = spec.value(field);
                if value.is_finite() {
                    let nearest = value.clamp(field.min, field.max);
                    if let Err(again) = spec.with(field, nearest).settled() {
                        if again.field == field.key {
                            let wrong = if value < field.min { "too small" } else { "too large" };
                            let (_, range) = again.message.rsplit_once(": use ").expect("a refusal gives a range");
                            return Err(field.refuse(value, wrong, range.trim_end_matches('.')));
                        }
                    }
                }
                return Err(refusal);
            }
        }
        let name = spec.screw.name();

        // The joint: the lip and the cover's wall beside the groove share what the gap leaves
        // of the wall, and each needs two lines of a 0.4 mm nozzle. A printing rule: SolidCraft
        // makes the lip and groove in any wall (built: wall 0.5, 0.8, 1.0, 1.2 with gap 0.2;
        // each slid exactly the gap either way). At the limit, wall 1.8 with gap 0.2 and wall
        // 1.7 with gap 0.1 build and slide 0.2 and 0.1 (plugin case `thin-wall`).
        let thinnest_wall = rounded(2.0 * THINNEST + spec.joint_gap());
        if hundredths(spec.wall()) < hundredths(thinnest_wall) {
            return Err(field::WALL.refuse(
                spec.wall(),
                &format!(
                    "too small for the joint (a lip and a groove wall of {} mm each beside the {} mm gap)",
                    shown(THINNEST),
                    shown(spec.joint_gap())
                ),
                &range_text(thinnest_wall, field::WALL.max),
            ));
        }

        // The countersink stays within the floor, where there is material round it; deeper, its
        // cone would widen inside the standoff, whose wall round the hole is 1.55 mm. SolidCraft
        // builds either (M3 in a floor of 0.8: built), so this is the plugin's rule.
        let thinnest_floor = step_up(spec.countersink_depth());
        if hundredths(spec.floor()) < hundredths(thinnest_floor) {
            return Err(field::FLOOR.refuse(
                spec.floor(),
                &format!("too small for the countersink of an {name} screw"),
                &range_text(thinnest_floor, field::FLOOR.max),
            ));
        }

        // The clearance leaves room for a hole within reach of a wall: the nearest a hole may
        // be to the board's edge, and the clearance beyond it, together at most `REACH`.
        let largest_clearance = spec.largest_clearance();
        if hundredths(spec.clearance()) > hundredths(largest_clearance) {
            return Err(field::CLEARANCE.refuse(
                spec.clearance(),
                &format!(
                    "too large for a screw column to be held by a wall (a hole at least {} mm from the board's edge is then more than {} mm from the wall)",
                    shown(spec.nearest_hole()),
                    shown(REACH)
                ),
                &range_text(field::CLEARANCE.min, largest_clearance),
            ));
        }

        // The holes on the board, one axis at a time. A range a refusal gives also keeps the
        // holes of this axis within reach of a wall when those of the other axis are not
        // (`out_of_reach`), so that a value from it is not refused again for the same field.
        let nearest = spec.nearest_hole();
        let limit = step_down(REACH - spec.clearance());
        let axes = [
            (&field::BOARD_LENGTH, &field::HOLE_SPACING_ALONG, &field::HOLE_OFFSET_ALONG, "length", 1),
            (&field::BOARD_WIDTH, &field::HOLE_SPACING_ACROSS, &field::HOLE_OFFSET_ACROSS, "width", 0),
        ];
        for (board, spacing, offset, side, other) in axes {
            let (b, s, o) = (spec.value(board), spec.value(spacing), spec.value(offset));
            let other_held = spec.axis_in_reach(other);
            // the board holds two holes of this screw at the smallest spacing
            let smallest_board = step_up(spacing.min + 2.0 * nearest);
            if hundredths(b) < hundredths(smallest_board) {
                return Err(board.refuse(
                    b,
                    &format!("too small for two {name} screws {} mm apart", shown(spacing.min)),
                    &range_text(smallest_board, board.max),
                ));
            }
            // both holes lie on the board, the nearest distance from its edges
            let widest = step_down(b - 2.0 * nearest).min(spacing.max);
            if hundredths(s) > hundredths(widest) {
                // within reach: the far holes no further from their wall than the near ones may be
                let smallest =
                    if other_held || hundredths(o) > hundredths(limit) { spacing.min } else { step_up(b - o - limit).max(spacing.min) };
                let range = if smallest <= widest {
                    range_text(smallest, widest)
                } else {
                    spec.spacing_with_offset(offset, widest, nearest, limit, b)
                };
                return Err(spacing.refuse(s, &format!("too large for {name} screws on the board's {} mm {side}", shown(b)), &range));
            }
            let furthest = step_down(b - s - nearest).min(offset.max);
            if hundredths(o) < hundredths(nearest) || hundredths(o) > hundredths(furthest) {
                let wrong = if hundredths(o) < hundredths(nearest) {
                    format!("too small for an {name} screw and its column beside the wall")
                } else {
                    format!("too large for the holes {} mm further on, which would be too near the board's far edge or off it", shown(s))
                };
                let (from, to) = if other_held { (nearest, furthest) } else { (step_up(b - s - limit).max(nearest), furthest.min(limit)) };
                let range = if from <= to {
                    range_text(from, to)
                } else {
                    // no first hole keeps both holes on the board and within reach with this
                    // spacing: say what the spacing must come to as well
                    spec.both_within_reach(spacing, nearest, limit, b)
                };
                return Err(offset.refuse(o, &wrong, &range));
            }
        }

        // Every column is held by a wall: its hole is within reach of one (see `REACH`).
        if let Some(refusal) = spec.out_of_reach() {
            return Err(refusal);
        }

        // The corner radius: 0 or a real round, and no more than the outline and the columns
        // leave room for.
        let radius = spec.corner_radius();
        if hundredths(radius) != 0 {
            // the largest radius is found by trying each step, so only for a refusal's message
            if hundredths(radius) < hundredths(field::SMALLEST_RADIUS) {
                return Err(field::CORNER_RADIUS.refuse(radius, "too small", &radius_range(spec.largest_corner_radius())));
            }
            let fault = spec.radius_fault(radius);
            let largest = if fault.is_some() { spec.largest_corner_radius() } else { radius };
            match fault {
                Some("outline") => {
                    let (side, name) = if spec.outside_width() <= spec.outside_length() {
                        (spec.outside_width(), "width")
                    } else {
                        (spec.outside_length(), "length")
                    };
                    return Err(field::CORNER_RADIUS.refuse(
                        radius,
                        &format!("too large for the {} mm outside {name}", shown(side)),
                        &radius_range(largest),
                    ));
                }
                Some("board") => {
                    // the clearance that would leave the square corners free at this radius
                    let clearance = step_up(spec.inside_corner_radius() * (2f64.sqrt() - 1.0) / 2f64.sqrt());
                    let or_clearance = if clearance <= field::CLEARANCE.max {
                        format!(", or a clearance of at least {} mm", shown(clearance))
                    } else {
                        String::new()
                    };
                    return Err(field::CORNER_RADIUS.refuse(
                        radius,
                        &format!(
                            "too large for a board with square corners at {} mm clearance (the round inside corners would touch them)",
                            shown(spec.clearance())
                        ),
                        &format!("{}{or_clearance}", radius_range(largest)),
                    ));
                }
                Some(_) => {
                    return Err(field::CORNER_RADIUS.refuse(
                        radius,
                        "too large for the screw columns in the corners",
                        &radius_range(largest),
                    ));
                }
                None => {}
            }
        }
        Ok(spec)
    }

    /// Whether both holes of one axis (0 along the length, 1 across the width) are within reach
    /// of their walls: then every hole's column is held, whatever the other axis.
    fn axis_in_reach(&self, axis: usize) -> bool {
        let corners = self.corners();
        let reach = REACH + 1e-9;
        match axis {
            0 => corners[0].along <= reach && corners[1].along <= reach,
            _ => corners[0].across <= reach && corners[2].across <= reach,
        }
    }

    /// The largest clearance that leaves a hole room within reach of a wall: the nearest a hole
    /// may be to the board's edge (which itself shrinks as the clearance grows, down to half
    /// the clearance hole) and the clearance together at most `REACH`.
    pub fn largest_clearance(&self) -> f64 {
        let fits = |c: f64| {
            let spec = self.with(&field::CLEARANCE, c);
            hundredths(spec.nearest_hole()) <= hundredths(step_down(REACH - c))
        };
        let mut h = hundredths(field::CLEARANCE.max);
        while h > hundredths(field::CLEARANCE.min) && !fits(h as f64 / 100.0) {
            h -= 1;
        }
        h as f64 / 100.0
    }

    /// What a refusal says when no first hole alone will do: both holes of the axis within
    /// reach, the far row brought as near its wall by first hole and spacing together.
    fn both_within_reach(&self, spacing: &Field, nearest: f64, limit: f64, board: f64) -> String {
        format!(
            "{}, with a {} that brings the far holes as near their wall (first hole and spacing together {})",
            range_text(nearest, limit),
            spacing.title.to_lowercase(),
            range_text(step_up(board - limit), step_down(board - nearest))
        )
    }

    /// What a spacing refusal says when no spacing alone will do: the spacing at most `widest`,
    /// with a first hole that brings the far holes within reach.
    fn spacing_with_offset(&self, offset: &Field, widest: f64, nearest: f64, limit: f64, board: f64) -> String {
        format!(
            "at most {} mm, with a {} that brings the far holes as near their wall (first hole and spacing together {})",
            shown(widest),
            offset.title.to_lowercase(),
            range_text(step_up(board - limit), step_down(board - nearest))
        )
    }

    /// The refusal of a hole that no wall is within reach of, if there is one. Called when both
    /// axes' holes lie on the board.
    fn out_of_reach(&self) -> Option<Refusal> {
        let corners = self.corners();
        corners.iter().find(|corner| self.hold(corner).is_none())?;
        let c = self.clearance();
        let nearest = self.nearest_hole();
        let limit = step_down(REACH - c);
        let about = format!("held by a wall (at most {} mm from its inside)", shown(REACH));
        // One axis must bring all its holes within reach. The axis that is nearer to it is the
        // one named: the one whose furthest hole is less far out.
        let axes = [
            (&field::BOARD_LENGTH, &field::HOLE_SPACING_ALONG, &field::HOLE_OFFSET_ALONG, corners[0].along, corners[1].along),
            (&field::BOARD_WIDTH, &field::HOLE_SPACING_ACROSS, &field::HOLE_OFFSET_ACROSS, corners[0].across, corners[2].across),
        ];
        let (board, spacing, offset, near, far) = if axes[0].3.max(axes[0].4) <= axes[1].3.max(axes[1].4) { axes[0] } else { axes[1] };
        let (b, s, o) = (self.value(board), self.value(spacing), self.value(offset));
        if near > REACH + 1e-9 {
            // With this spacing, the first hole may be where both rows are within reach.
            let (from, to) = (nearest.max(step_up(b - s - limit)), limit.min(step_down(b - s - nearest)));
            if hundredths(from) <= hundredths(to) {
                return Some(offset.refuse(o, &format!("too large for a screw column {about}"), &range_text(from, to)));
            }
            // No first hole does with this spacing: both must change.
            return Some(offset.refuse(
                o,
                &format!("too large for a screw column {about}"),
                &self.both_within_reach(spacing, nearest, limit, b),
            ));
        }
        debug_assert!(far > REACH + 1e-9);
        // the far holes come within reach when the spacing is at least this
        let smallest = step_up(b - o - limit).max(spacing.min);
        let widest = step_down(b - o - nearest).min(spacing.max);
        let range =
            if smallest <= widest { range_text(smallest, widest) } else { self.spacing_with_offset(offset, widest, nearest, limit, b) };
        Some(spacing.refuse(s, &format!("too small for the far screw columns to be {about}"), &range))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::*;

    fn case() -> CaseSpec {
        CaseSpec::default()
    }

    fn settled(spec: CaseSpec) -> Result<(), Refusal> {
        spec.settled().map(|_| ())
    }

    fn refused(spec: CaseSpec) -> Refusal {
        spec.settled().expect_err("should be refused")
    }

    fn message(spec: CaseSpec) -> String {
        refused(spec).message
    }

    /// The small board of the plugin cases: 51 x 21, holes 47 x 11.4, M2.
    fn small() -> CaseSpec {
        CaseSpec { screw: Screw::M2, ..case() }
            .with(&BOARD_LENGTH, 51.0)
            .with(&BOARD_WIDTH, 21.0)
            .with(&HOLE_SPACING_ALONG, 47.0)
            .with(&HOLE_SPACING_ACROSS, 11.4)
            .with(&HOLE_OFFSET_ALONG, 2.0)
            .with(&HOLE_OFFSET_ACROSS, 4.8)
    }

    /// The large board of the plugin cases: 160 x 100, holes 150 x 90, M3.
    fn large() -> CaseSpec {
        CaseSpec { screw: Screw::M3, ..case() }
            .with(&BOARD_LENGTH, 160.0)
            .with(&BOARD_WIDTH, 100.0)
            .with(&HOLE_SPACING_ALONG, 150.0)
            .with(&HOLE_SPACING_ACROSS, 90.0)
            .with(&HOLE_OFFSET_ALONG, 5.0)
            .with(&HOLE_OFFSET_ACROSS, 5.0)
    }

    #[test]
    fn the_default_case_is_built_as_asked() {
        assert_eq!(case().settled(), Ok(case()));
        assert_eq!(case().screw, Screw::M2_5);
    }

    #[test]
    fn the_outside_is_board_clearance_and_walls() {
        let spec = case();
        assert_eq!((spec.outside_length(), spec.outside_width()), (91.0, 62.0));
        // floor 2 + standoff 5 + board 1.6 = 8.6: the split; + room 16 = 24.6; + top 2
        assert!((spec.split() - 8.6).abs() < 1e-12);
        assert!((spec.ceiling() - 24.6).abs() < 1e-12);
        assert!((spec.outside_height() - 26.6).abs() < 1e-12);
        assert_eq!(spec.name("c1"), "c1 Case 91 x 62 x 26.6");
        assert_eq!(spec.with(&WALL, 2.31).name("c7"), "c7 Case 91.62 x 62.62 x 26.6");
    }

    #[test]
    fn the_case_stands_with_its_outside_corner_at_its_position() {
        let spec = case().with(&POS_X, 100.0).with(&POS_Y, -50.0);
        assert_eq!(spec.footprint(), Footprint { x0: 100.0, y0: -50.0, x1: 191.0, y1: 12.0 });
        assert_eq!(spec.board_corner(), (103.0, -47.0));
        assert_eq!(spec.first_hole(), (106.5, -43.5));
        assert_eq!(spec.pattern_middle(), (135.5, -19.0));
    }

    #[test]
    fn the_joint_s_sizes() {
        let spec = case();
        assert!((spec.lip_width() - 0.9).abs() < 1e-12);
        assert!((spec.column_foot() - 8.8).abs() < 1e-12);
        assert!((spec.column_length() - 15.8).abs() < 1e-12);
        assert_eq!(spec.pilot_depth(), 10.0);
        assert!((spec.web_bottom() - 10.4).abs() < 1e-12);
        // a low cover: the pilot hole ends half a millimetre under the ceiling
        assert!((case().with(&ROOM_ABOVE, 5.0).pilot_depth() - 4.3).abs() < 1e-12);
        assert!((case().with(&ROOM_ABOVE, 10.7).pilot_depth() - 10.0).abs() < 1e-12);
        assert!((case().with(&ROOM_ABOVE, 10.6).pilot_depth() - 9.9).abs() < 1e-12);
    }

    /// The Pi-sized default: the two holes by the card end are 4.5 from both walls (corner
    /// blocks); the other two are 24.5 from the far end wall and 4.5 from a side wall (webs).
    #[test]
    fn the_default_s_columns_are_held_as_in_the_trial() {
        let spec = case();
        let corners = spec.corners();
        let seen: Vec<(f64, f64, Option<Hold>)> = corners.iter().map(|c| (c.along, c.across, spec.hold(c))).collect();
        assert_eq!(
            seen,
            [
                (4.5, 4.5, Some(Hold::CornerBlock)),
                (24.5, 4.5, Some(Hold::WebToSideWall)),
                (4.5, 4.5, Some(Hold::CornerBlock)),
                (24.5, 4.5, Some(Hold::WebToSideWall)),
            ]
        );
        // radius 3 in a wall of 2: inside radius 1, so each block is two boxes beside a
        // 0.25 mm square left out at the corner; a web is one box as wide as the column
        let rects = spec.hold_rects();
        assert_eq!(rects.len(), 6);
        assert_eq!(rects[0], Rect { x0: 2.0, x1: 6.5, y0: 2.25, y1: 6.5 });
        assert_eq!(rects[1], Rect { x0: 2.25, x1: 6.5, y0: 2.0, y1: 6.5 });
        // the web of the hole at 61.5 along: 5.5 wide round x = 64.5, from the wall to the hole
        assert_eq!(rects[2], Rect { x0: 61.75, x1: 67.25, y0: 2.0, y1: 6.5 });
        // the far side's are mirrored
        assert_eq!(rects[3], Rect { x0: 2.0, x1: 6.5, y0: 55.5, y1: 59.75 });
        assert_eq!(rects[5], Rect { x0: 61.75, x1: 67.25, y0: 55.5, y1: 60.0 });
    }

    #[test]
    fn square_inside_corners_take_one_box_a_block() {
        let spec = case().with(&CORNER_RADIUS, 2.0);
        assert_eq!(spec.hold_rects().len(), 4);
        assert_eq!(spec.hold_rects()[0], Rect { x0: 2.0, x1: 6.5, y0: 2.0, y1: 6.5 });
    }

    /// The volumes SolidCraft 0.54.1 measured (`inspect.measure`) for cases built with the
    /// plugin's commands; the plugin's cases hold each build to the calculated value again.
    #[test]
    fn the_volumes_are_the_ones_solidcraft_measures() {
        let builds = [
            ("the default", case(), 15883.1575, 22245.8630),
            ("radius 0", case().with(&CORNER_RADIUS, 0.0), 15947.2935, 22372.0163),
            ("radius 0.1", case().with(&CORNER_RADIUS, 0.1), 15947.2196, 22371.8618),
            ("radius 1.99", case().with(&CORNER_RADIUS, 1.99), 15918.0588, 22310.8275),
            ("radius 2.01", case().with(&CORNER_RADIUS, 2.01), 15916.4026, 22311.4957),
            ("radius 8.4", case().with(&CORNER_RADIUS, 8.4), 15642.5803, 21628.6068),
            ("wall 4, radius 12.12", case().with(&WALL, 4.0).with(&CORNER_RADIUS, 12.12), 21044.6462, 31481.5826),
            ("the small board", small(), 5660.5993, 9654.5901),
            ("the small board, radius 8.4", small().with(&CORNER_RADIUS, 8.4), 5420.0221, 8844.7129),
            ("room above 5", case().with(&ROOM_ABOVE, 5.0), 15883.1575, 14205.7412),
            ("room above 300", case().with(&ROOM_ABOVE, 300.0), 15883.1575, 231866.0568),
            ("the large board", large(), 43241.1580, 54345.6963),
            ("wall 1.8", case().with(&WALL, 1.8), 15316.2507, 21204.2011),
            ("wall 10, radius 12", case().with(&WALL, 10.0).with(&CORNER_RADIUS, 12.0), 39984.3510, 66654.7334),
            ("standoff 1, board 0.4", case().with(&STANDOFF_HEIGHT, 1.0).with(&BOARD_THICKNESS, 0.4), 12472.9611, 22245.8630),
            ("standoff 50, board 5", case().with(&STANDOFF_HEIGHT, 50.0).with(&BOARD_THICKNESS, 5.0), 48297.6266, 22245.8630),
            ("M3 in a floor of 1.76", CaseSpec { screw: Screw::M3, ..case() }.with(&FLOOR, 1.76), 14526.7482, 22389.2391),
            ("clearance 0.2", case().with(&CLEARANCE, 0.2), 15305.5575, 21257.9910),
            (
                "holes 9 from the corner (blocks at the reach)",
                case().with(&HOLE_OFFSET_ALONG, 9.0).with(&HOLE_OFFSET_ACROSS, 9.0).with(&HOLE_SPACING_ACROSS, 38.0),
                15883.1575,
                25369.8630,
            ),
        ];
        for (what, spec, base, cover) in builds {
            assert!((spec.base_volume() - base).abs() < 1e-3, "{what}: base {} against {base}", spec.base_volume());
            assert!((spec.cover_volume() - cover).abs() < 1e-3, "{what}: cover {} against {cover}", spec.cover_volume());
        }
    }

    #[test]
    fn wall_in_a_corner_box() {
        // a box that holds the whole round: the square less the quarter disc
        assert!((wall_in_box(4.5, 4.5, 1.0) - (1.0 - PI / 4.0)).abs() < 1e-12);
        assert!((wall_in_box(6.0, 6.0, 6.0) - 36.0 * (1.0 - PI / 4.0)).abs() < 1e-12);
        // a box wholly in the wall at the corner
        assert!((wall_in_box(1.0, 1.0, 6.0) - 1.0).abs() < 1e-12);
        // no round, no wall
        assert_eq!(wall_in_box(4.5, 4.5, 0.0), 0.0);
        // a box that leaves the round on one side: more than none, less than all of it
        let part = wall_in_box(4.5, 4.5, 6.0);
        assert!(part > 7.5 && part < 36.0 * (1.0 - PI / 4.0), "{part}");
    }

    #[test]
    fn inside_a_round_corner() {
        assert_eq!(inside_corner(5.0, 3.0, 0.0), 3.0);
        assert_eq!(inside_corner(5.0, 3.0, 2.0), 3.0);
        // on the diagonal of a round of 10: the corner point is 10 (sqrt 2 - 1) outside
        assert!((inside_corner(0.0, 0.0, 10.0) + 10.0 * (2f64.sqrt() - 1.0)).abs() < 1e-12);
        assert!((inside_corner(10.0 - 5.0 * 2f64.sqrt(), 10.0 - 5.0 * 2f64.sqrt(), 10.0)).abs() < 1e-12);
    }

    // ---- refusals ------------------------------------------------------------------------

    #[test]
    fn every_range_takes_both_its_ends_alone() {
        for field in &FIELDS {
            for end in [field.min, field.max] {
                assert_eq!(field.check(end), Ok(()), "{} {end}", field.title);
            }
        }
    }

    #[test]
    fn every_range_refuses_just_outside_with_its_message() {
        let expected = [
            ("board_length", 9.99, "Board length 9.99 mm is too small: use 10 to 400 mm."),
            ("board_length", 400.01, "Board length 400.01 mm is too large: use 10 to 400 mm."),
            ("board_width", 9.99, "Board width 9.99 mm is too small: use 10 to 400 mm."),
            ("board_width", 400.01, "Board width 400.01 mm is too large: use 10 to 400 mm."),
            ("board_thickness", 0.39, "Board thickness 0.39 mm is too small: use 0.4 to 5 mm."),
            ("board_thickness", 5.01, "Board thickness 5.01 mm is too large: use 0.4 to 5 mm."),
            ("hole_spacing_along", 7.99, "Hole spacing along the length 7.99 mm is too small: use 8 to 390 mm."),
            ("hole_spacing_along", 390.01, "Hole spacing along the length 390.01 mm is too large: use 8 to 390 mm."),
            ("hole_spacing_across", 7.99, "Hole spacing across the width 7.99 mm is too small: use 8 to 390 mm."),
            ("hole_spacing_across", 390.01, "Hole spacing across the width 390.01 mm is too large: use 8 to 390 mm."),
            ("hole_offset_along", 0.99, "First hole from the corner, along 0.99 mm is too small: use 1 to 200 mm."),
            ("hole_offset_along", 200.01, "First hole from the corner, along 200.01 mm is too large: use 1 to 200 mm."),
            ("hole_offset_across", 0.99, "First hole from the corner, across 0.99 mm is too small: use 1 to 200 mm."),
            ("hole_offset_across", 200.01, "First hole from the corner, across 200.01 mm is too large: use 1 to 200 mm."),
            ("standoff_height", 0.99, "Standoff height 0.99 mm is too small: use 1 to 50 mm."),
            ("standoff_height", 50.01, "Standoff height 50.01 mm is too large: use 1 to 50 mm."),
            ("room_above", 4.99, "Room above the board 4.99 mm is too small: use 5 to 300 mm."),
            ("room_above", 300.01, "Room above the board 300.01 mm is too large: use 5 to 300 mm."),
            ("clearance", 0.19, "Clearance round the board 0.19 mm is too small: use 0.2 to 10 mm."),
            ("clearance", 10.01, "Clearance round the board 10.01 mm is too large: use 0.2 to 10 mm."),
            ("wall", 1.69, "Wall 1.69 mm is too small: use 1.7 to 10 mm."),
            ("wall", 10.01, "Wall 10.01 mm is too large: use 1.7 to 10 mm."),
            ("floor", 0.79, "Floor 0.79 mm is too small: use 0.8 to 10 mm."),
            ("floor", 10.01, "Floor 10.01 mm is too large: use 0.8 to 10 mm."),
            ("top", 0.79, "Top 0.79 mm is too small: use 0.8 to 10 mm."),
            ("top", 10.01, "Top 10.01 mm is too large: use 0.8 to 10 mm."),
            ("corner_radius", -0.01, "Outside corner radius -0.01 mm is too small: use 0, or 0.1 to 50 mm."),
            ("corner_radius", 50.01, "Outside corner radius 50.01 mm is too large: use 0, or 0.1 to 50 mm."),
            ("joint_gap", 0.09, "Joint gap 0.09 mm is too small: use 0.1 to 0.5 mm."),
            ("joint_gap", 0.51, "Joint gap 0.51 mm is too large: use 0.1 to 0.5 mm."),
            ("pos_x", -10000.01, "Position X -10000.01 mm is too small: use -10000 to 10000 mm."),
            ("pos_x", 10000.01, "Position X 10000.01 mm is too large: use -10000 to 10000 mm."),
            ("pos_y", -10000.01, "Position Y -10000.01 mm is too small: use -10000 to 10000 mm."),
            ("pos_y", 10000.01, "Position Y 10000.01 mm is too large: use -10000 to 10000 mm."),
        ];
        // every field at both ends, none forgotten
        for field in &FIELDS {
            assert_eq!(expected.iter().filter(|(key, ..)| *key == field.key).count(), 2, "{}", field.title);
        }
        for (key, value, text) in expected {
            let field = FIELDS.iter().find(|f| f.key == key).unwrap();
            let got = refused(case().with(field, value));
            assert_eq!(got.field, field.key);
            // a field whose nearest value in range is refused by the rules that tie it to the
            // others is given their range, which lies within its own (board 12 to 400 with the
            // default spacing, spacing along 8 to 81 on the default board)
            let (head, _) = text.split_once(": use ").unwrap();
            assert!(got.message.starts_with(head), "{}", got.message);
            if got.message != text {
                let range = got.message.rsplit_once(": use ").unwrap().1;
                let ends: Vec<f64> = range
                    .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                    .filter_map(|w| w.trim_end_matches('.').parse().ok())
                    .collect();
                assert!(ends.iter().all(|e| *e >= field.min && *e <= field.max), "{key} {value}: {}", got.message);
            }
            assert_eq!(
                refused(case().with(&HOLE_SPACING_ALONG, 390.01)).message,
                "Hole spacing along the length 390.01 mm is too large: use 8 to 81 mm."
            );
            assert_eq!(refused(case().with(&WALL, 1.69)).message, "Wall 1.69 mm is too small: use 1.8 to 10 mm.");
        }
    }

    /// The review: clearance 8.6 to 10 passed its range but nothing could be built, and the
    /// refusal blamed the hole offset with "use 1.45 to 1 mm".
    #[test]
    fn a_clearance_that_leaves_no_hole_within_reach_is_refused_naming_clearance() {
        assert_eq!(case().largest_clearance(), 8.55);
        let refusal = refused(case().with(&CLEARANCE, 9.0));
        assert_eq!(
            refusal,
            Refusal {
                field: "clearance",
                message: "Clearance round the board 9 mm is too large for a screw column to be held by a wall (a hole at least 1.45 mm from the board's edge is then more than 10 mm from the wall): use 0.2 to 8.55 mm.".into()
            }
        );
        assert_ne!(refused(case().with(&CLEARANCE, 8.55)).field, "clearance");
    }

    /// The review: offset and spacing ranges that ignored the reach rule were refused again.
    #[test]
    fn hole_ranges_keep_the_holes_within_reach() {
        let spec = CaseSpec { screw: Screw::M2, ..case() }
            .with(&BOARD_LENGTH, 156.31)
            .with(&BOARD_WIDTH, 27.27)
            .with(&HOLE_OFFSET_ALONG, 24.53)
            .with(&HOLE_OFFSET_ACROSS, 2.09)
            .with(&HOLE_SPACING_ALONG, 129.38)
            .with(&HOLE_SPACING_ACROSS, 24.01)
            .with(&CORNER_RADIUS, 11.69)
            .with(&WALL, 3.45)
            .with(&CLEARANCE, 1.08);
        let refusal = refused(spec);
        let (_, range) = refusal.message.rsplit_once(": use ").unwrap();
        let low: f64 = range.split(' ').next().unwrap().parse().unwrap();
        let field = FIELDS.iter().find(|f| f.key == refusal.field).unwrap();
        if let Err(again) = spec.with(field, low).settled() {
            assert_ne!(again.field, refusal.field, "{} then {}", refusal.message, again.message);
        }
    }

    #[test]
    fn the_first_field_out_of_range_is_the_one_named() {
        let spec = case().with(&BOARD_WIDTH, 5.0).with(&WALL, 0.1).with(&CORNER_RADIUS, 90.0);
        assert_eq!(refused(spec).field, "board_width");
    }

    /// Every length is rounded to 0.01 mm before anything else.
    #[test]
    fn lengths_are_rounded_to_a_hundredth_first() {
        let spec = case().with(&WALL, 2.0002).with(&FLOOR, 1.9999996).with(&CORNER_RADIUS, 2.000001).with(&POS_X, 10.004);
        let built = spec.settled().unwrap();
        assert_eq!((built.wall(), built.floor(), built.corner_radius(), built.pos_x()), (2.0, 2.0, 2.0, 10.0));
        // 10.004 is 10; 10.005 is 10.01 and out of range
        assert_eq!(settled(case().with(&WALL, 10.004)), Ok(()));
        assert_eq!(message(case().with(&WALL, 10.006)), "Wall 10.01 mm is too large: use 1.7 to 10 mm.");
    }

    /// Printing rule, with builds at the limit: wall 1.8 with gap 0.2 and wall 1.7 with gap 0.1
    /// build and slide the gap asked.
    #[test]
    fn the_wall_holds_a_lip_a_gap_and_a_groove_wall() {
        assert_eq!(settled(case().with(&WALL, 1.8)), Ok(()));
        assert_eq!(settled(case().with(&WALL, 1.7).with(&JOINT_GAP, 0.1)), Ok(()));
        assert_eq!(
            refused(case().with(&WALL, 1.79)),
            Refusal {
                field: "wall",
                message: "Wall 1.79 mm is too small for the joint (a lip and a groove wall of 0.8 mm each beside the 0.2 mm gap): use 1.8 to 10 mm.".into()
            }
        );
        assert_eq!(
            message(case().with(&JOINT_GAP, 0.5)),
            "Wall 2 mm is too small for the joint (a lip and a groove wall of 0.8 mm each beside the 0.5 mm gap): use 2.1 to 10 mm."
        );
        assert_eq!(settled(case().with(&JOINT_GAP, 0.4)), Ok(()));
        // the lip and the groove's wall are then 0.8 each
        let thin = case().with(&WALL, 1.8);
        assert!((thin.lip_width() - 0.8).abs() < 1e-12);
        assert!((thin.wall() - thin.lip_width() - thin.joint_gap() - 0.8).abs() < 1e-12);
    }

    #[test]
    fn the_floor_holds_the_countersink() {
        let m3 = CaseSpec { screw: Screw::M3, ..case() };
        assert_eq!(settled(m3.with(&FLOOR, 1.76)), Ok(()));
        assert_eq!(
            refused(m3.with(&FLOOR, 1.75)),
            Refusal { field: "floor", message: "Floor 1.75 mm is too small for the countersink of an M3 screw: use 1.76 to 10 mm.".into() }
        );
        assert_eq!(message(case().with(&FLOOR, 1.0)), "Floor 1 mm is too small for the countersink of an M2.5 screw: use 1.4 to 10 mm.");
        assert_eq!(settled(case().with(&FLOOR, 1.4)), Ok(()));
        // an M2 countersink is 1.1 deep
        assert_eq!(settled(small().with(&FLOOR, 1.1)), Ok(()));
        assert_eq!(message(small().with(&FLOOR, 0.8)), "Floor 0.8 mm is too small for the countersink of an M2 screw: use 1.1 to 10 mm.");
        // a case stored with the sizes of before keeps its countersink, and its floor
        let before = CaseSpec { sizes: Some(Screw::M3.sizes_before_2026_12_05()), ..m3 };
        assert_eq!(settled(before.with(&FLOOR, 1.3)), Ok(()));
    }

    /// A hole's least distance from the board's edge: on the board, the standoff out of the
    /// wall, the column a gap from the lip. Built at the limit: hole 2 from the edge, clearance 1.
    #[test]
    fn a_hole_keeps_its_distance_from_the_board_s_edge() {
        // M2.5: standoff 6 -> 3 - clearance 1 = 2; column 5.5 -> 2.75 + 0.2 - 1 = 1.95; hole 1.45
        assert_eq!(case().nearest_hole(), 2.0);
        // with more clearance the hole itself decides: 1.45
        assert_eq!(case().with(&CLEARANCE, 3.0).nearest_hole(), 1.45);
        // with a wide gap the column decides: 2.75 + 0.5 - 1 = 2.25
        assert_eq!(case().with(&WALL, 3.0).with(&JOINT_GAP, 0.5).nearest_hole(), 2.25);
        assert_eq!(small().nearest_hole(), 1.75);

        let at = |offset: f64| case().with(&HOLE_OFFSET_ALONG, offset).with(&HOLE_OFFSET_ACROSS, offset);
        assert_eq!(settled(at(2.0).with(&HOLE_SPACING_ALONG, 81.0).with(&HOLE_SPACING_ACROSS, 52.0)), Ok(()));
        assert_eq!(
            refused(at(1.99)),
            Refusal {
                field: "hole_offset_along",
                message: "First hole from the corner, along 1.99 mm is too small for an M2.5 screw and its column beside the wall: use 2 to 25 mm.".into()
            }
        );
        assert_eq!(
            message(case().with(&HOLE_OFFSET_ACROSS, 1.5)),
            "First hole from the corner, across 1.5 mm is too small for an M2.5 screw and its column beside the wall: use 2 to 5 mm."
        );
    }

    #[test]
    fn both_holes_of_a_row_lie_on_the_board() {
        // 85 long: spacing at most 85 - 2 x 2 = 81
        assert_eq!(
            refused(case().with(&HOLE_SPACING_ALONG, 81.01)),
            Refusal {
                field: "hole_spacing_along",
                message: "Hole spacing along the length 81.01 mm is too large for M2.5 screws on the board's 85 mm length: use 8 to 81 mm."
                    .into()
            }
        );
        assert_eq!(
            message(case().with(&HOLE_SPACING_ACROSS, 60.0)),
            "Hole spacing across the width 60 mm is too large for M2.5 screws on the board's 56 mm width: use 43.5 to 52 mm."
        );
        // (the far holes along the length are 24.5 from their wall, so those across must be
        // within reach: 56 - 3.5 - 9 = 43.5 at least; 8 would be refused again)
        assert_eq!(settled(case().with(&HOLE_SPACING_ACROSS, 43.5)), Ok(()));
        assert_eq!(refused(case().with(&HOLE_SPACING_ACROSS, 43.49)).field, "hole_spacing_across");
        // spacing 58 from 3.5: the far holes are 23.5 from the far edge; from 25 they are 2
        assert_eq!(settled(case().with(&HOLE_OFFSET_ALONG, 9.0)), Ok(()));
        assert_eq!(
            refused(case().with(&HOLE_OFFSET_ACROSS, 5.01)),
            Refusal {
                field: "hole_offset_across",
                message: "First hole from the corner, across 5.01 mm is too large for the holes 49 mm further on, which would be too near the board's far edge or off it: use 2 to 5 mm.".into()
            }
        );
        // a board too small for two screws
        assert_eq!(
            message(case().with(&BOARD_WIDTH, 11.0)),
            "Board width 11 mm is too small for two M2.5 screws 8 mm apart: use 12 to 400 mm."
        );
    }

    /// A design rule (see `REACH`): a hole more than 10 mm from every wall's inside has nothing
    /// to hold its column. Built at the limit: holes 9 from the corner with clearance 1.
    #[test]
    fn every_column_is_within_reach_of_a_wall() {
        let both = |offset: f64| case().with(&HOLE_OFFSET_ALONG, offset).with(&HOLE_OFFSET_ACROSS, offset).with(&HOLE_SPACING_ACROSS, 30.0);
        // 9 + clearance 1 = 10 from both walls: corner blocks; the far row is 17 + 1 from its wall
        assert_eq!(settled(both(9.0).with(&HOLE_SPACING_ACROSS, 38.0)), Ok(()));
        // near holes 9.01 from the corner: 10.01 from both walls
        assert_eq!(
            refused(both(9.01).with(&HOLE_SPACING_ALONG, 66.98)),
            Refusal {
                field: "hole_offset_along",
                message: "First hole from the corner, along 9.01 mm is too large for a screw column held by a wall (at most 10 mm from its inside): use 2 to 9 mm, with a hole spacing along the length that brings the far holes as near their wall (first hole and spacing together 76 to 83 mm).".into()
            }
        );
        // the default's far holes along are 24.5 from the end wall, so the side walls must hold
        // them: holes 12 from the board's long edges are out of reach of every wall
        let spec = case().with(&HOLE_OFFSET_ACROSS, 12.0).with(&HOLE_SPACING_ACROSS, 32.0);
        assert_eq!(
            refused(spec),
            Refusal {
                field: "hole_offset_across",
                message: "First hole from the corner, across 12 mm is too large for a screw column held by a wall (at most 10 mm from its inside): use 2 to 9 mm, with a hole spacing across the width that brings the far holes as near their wall (first hole and spacing together 47 to 54 mm).".into()
            }
        );
        // what the message says does: 9 and 38 are together 47
        assert_eq!(settled(case().with(&HOLE_OFFSET_ACROSS, 9.0).with(&HOLE_SPACING_ACROSS, 38.0)), Ok(()));
        assert_eq!(settled(case().with(&HOLE_OFFSET_ACROSS, 2.0).with(&HOLE_SPACING_ACROSS, 52.0)), Ok(()));
        // with a spacing that can do, the first hole alone is named, with the range that fits
        assert_eq!(
            message(case().with(&HOLE_OFFSET_ACROSS, 9.5).with(&HOLE_SPACING_ACROSS, 40.0)),
            "First hole from the corner, across 9.5 mm is too large for a screw column held by a wall (at most 10 mm from its inside): use 7 to 9 mm."
        );
        assert_eq!(settled(case().with(&HOLE_OFFSET_ACROSS, 7.0).with(&HOLE_SPACING_ACROSS, 40.0)), Ok(()));
        // the near row within reach, the far row not: the spacing is what to change
        let spec = case().with(&HOLE_SPACING_ACROSS, 30.0);
        assert_eq!(
            refused(spec),
            Refusal {
                field: "hole_spacing_across",
                message: "Hole spacing across the width 30 mm is too small for the far screw columns to be held by a wall (at most 10 mm from its inside): use 43.5 to 50.5 mm.".into()
            }
        );
        assert_eq!(settled(case().with(&HOLE_SPACING_ACROSS, 43.5)), Ok(()));
    }

    /// Radius 0.1 builds; below a tenth only 0 is taken.
    #[test]
    fn a_radius_is_0_or_a_tenth_and_up() {
        let radius = |r: f64| case().with(&CORNER_RADIUS, r);
        assert_eq!(settled(radius(0.0)), Ok(()));
        assert_eq!(settled(radius(0.1)), Ok(()));
        // under half a hundredth is 0
        assert_eq!(radius(0.004).settled().map(|s| s.corner_radius()), Ok(0.0));
        for r in [0.01, 0.05, 0.09] {
            assert_eq!(
                refused(radius(r)),
                Refusal {
                    field: "corner_radius",
                    message: format!("Outside corner radius {r} mm is too small: use 0, or 0.1 to 5.41 mm.")
                }
            );
        }
    }

    /// A board's corners are taken as square: the round inside corners must leave them free.
    #[test]
    fn the_radius_stops_where_a_square_board_corner_would_touch() {
        // clearance 1: an inside radius up to 3.41, so in a wall of 2 an outside radius of 5.41
        assert_eq!(case().largest_corner_radius(), 5.41);
        assert_eq!(settled(case().with(&CORNER_RADIUS, 5.41)), Ok(()));
        assert_eq!(
            refused(case().with(&CORNER_RADIUS, 8.0)),
            Refusal {
                field: "corner_radius",
                message: "Outside corner radius 8 mm is too large for a board with square corners at 1 mm clearance (the round inside corners would touch them): use 0, or 0.1 to 5.41 mm, or a clearance of at least 1.76 mm.".into()
            }
        );
        // what the message says does
        assert_eq!(settled(case().with(&CORNER_RADIUS, 8.0).with(&CLEARANCE, 1.76)), Ok(()));
        assert!(case().with(&CORNER_RADIUS, 8.0).with(&CLEARANCE, 1.75).settled().is_err());
        assert_eq!(case().with(&WALL, 4.0).largest_corner_radius(), 7.41);
        assert_eq!(small().largest_corner_radius(), 5.41);
    }

    /// Builds on SolidCraft 0.54.1, made before the board's corners set a limit of their own, at
    /// clearance 1: the default case at radius 8.4 built, base and cover to their calculated
    /// volumes, and the cover slid 0.2 either way; so did wall 4 at 12.12; wall 1.8 at 7.4 and
    /// the small board at 8.4 built to their calculated volumes. Past the rule SolidCraft still
    /// builds, wrongly: the default at radius 10.2 came out with the base 0.24 mm³ under its
    /// calculated volume (a standoff in the round wall) and the cover 0.15 over (a block's corner
    /// through the round wall); wall 4 at 13.12 with base and cover overlapping. With more
    /// clearance the same limits are reached again (plugin cases `radius-largest`,
    /// `radius-at-the-columns`, and fit-check).
    #[test]
    fn the_radius_stops_where_the_columns_need_the_corner() {
        // clearance 2 leaves a square board free up to an inside radius of 6.83.
        let roomy = case().with(&CLEARANCE, 2.0);
        // wall 2: a block's corner stays 0.4 inside the round outside up to an inside radius of
        // 4 x (2 - 0.4) = 6.4
        assert_eq!(roomy.largest_corner_radius(), 8.4);
        assert_eq!(settled(roomy.with(&CORNER_RADIUS, 8.4)), Ok(()));
        assert_eq!(
            refused(roomy.with(&CORNER_RADIUS, 8.41)),
            Refusal {
                field: "corner_radius",
                message: "Outside corner radius 8.41 mm is too large for the screw columns in the corners: use 0, or 0.1 to 8.4 mm.".into()
            }
        );
        assert_eq!(roomy.with(&WALL, 1.8).largest_corner_radius(), 7.4);
        // holes 2 from the board's corner (3 from both walls, the standoff touching them): the
        // standoff stands clear of the round corner up to an inside radius of 3
        let near = |wall: f64| {
            case()
                .with(&HOLE_OFFSET_ALONG, 2.0)
                .with(&HOLE_OFFSET_ACROSS, 2.0)
                .with(&HOLE_SPACING_ALONG, 81.0)
                .with(&HOLE_SPACING_ACROSS, 52.0)
                .with(&WALL, wall)
        };
        assert_eq!(near(2.0).largest_corner_radius(), 5.0);
        assert_eq!(near(4.0).largest_corner_radius(), 7.0);
        assert_eq!(
            message(near(4.0).with(&CORNER_RADIUS, 7.01)),
            "Outside corner radius 7.01 mm is too large for the screw columns in the corners: use 0, or 0.1 to 7 mm."
        );
    }

    /// The largest radius is found by halving; here every step is tried.
    #[test]
    fn every_radius_up_to_the_largest_is_taken_and_none_beyond() {
        let cases = [
            case(),
            small(),
            large(),
            case().with(&WALL, 1.8),
            case().with(&WALL, 4.0),
            case().with(&WALL, 10.0),
            case().with(&CLEARANCE, 5.0),
            case().with(&CLEARANCE, 2.0),
            case()
                .with(&HOLE_OFFSET_ALONG, 2.0)
                .with(&HOLE_OFFSET_ACROSS, 2.0)
                .with(&HOLE_SPACING_ALONG, 81.0)
                .with(&HOLE_SPACING_ACROSS, 52.0),
            small().with(&WALL, 7.0),
        ];
        for spec in cases {
            let largest = hundredths(spec.largest_corner_radius());
            for h in 10..=5000 {
                let fault = spec.radius_fault(h as f64 / 100.0);
                assert_eq!(fault.is_none(), h <= largest, "radius {} against the largest {}", h as f64 / 100.0, largest as f64 / 100.0);
            }
        }
    }

    /// solid.fillet refuses more than half the shorter outside side (31.01 on a 91 x 62
    /// outline: "the largest radius that fits is 31 mm").
    #[test]
    fn the_radius_stops_at_half_the_shorter_outside_side() {
        // a narrow board in a thick wall with holes far from the corners along its length and
        // clearance enough for its square corners: outside 80 x 34, webs to the side walls
        let narrow = CaseSpec { screw: Screw::M2, ..case() }
            .with(&BOARD_LENGTH, 60.0)
            .with(&BOARD_WIDTH, 14.0)
            .with(&HOLE_SPACING_ALONG, 20.0)
            .with(&HOLE_SPACING_ACROSS, 8.0)
            .with(&HOLE_OFFSET_ALONG, 20.0)
            .with(&HOLE_OFFSET_ACROSS, 3.0)
            .with(&CLEARANCE, 3.0)
            .with(&WALL, 7.0);
        assert_eq!(narrow.outside_width(), 34.0);
        assert_eq!(settled(narrow.with(&CORNER_RADIUS, 17.0)), Ok(()));
        assert_eq!(
            message(narrow.with(&CORNER_RADIUS, 17.01)),
            "Outside corner radius 17.01 mm is too large for the 34 mm outside width: use 0, or 0.1 to 17 mm."
        );
    }

    #[test]
    fn the_plugin_cases_boards_are_taken() {
        assert_eq!(settled(small()), Ok(()));
        assert_eq!(settled(large()), Ok(()));
        // the small board's holes are 2 and 4.8 from the edges: blocks in all four corners
        assert!(small().corners().iter().all(|c| small().hold(c) == Some(Hold::CornerBlock)));
    }
}
