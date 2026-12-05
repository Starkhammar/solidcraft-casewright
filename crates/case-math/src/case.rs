//! A case: its specification, every size that follows, and the rules that refuse it.
//!
//! The case is split low. The BASE is the floor, a standoff under each of the board's mounting
//! holes, and a rim as high as the board's top surface with a lip on it. The COVER is the four
//! walls and the top, with a groove for the lip and a screw column over each hole that a wall
//! is near enough to hold, fused to the cover's walls. A screw goes up through floor, standoff
//! and board into the column.
//!
//! The holes are a rectangular pattern of four (the quick way), a list of up to eight, or none.
//! How each hole is held (`Fix`): by a column, by a short screw from above into its standoff
//! when no wall is within reach, or by a locating pin when it is under 2 mm. What else a board
//! with too few holes needs (columns in the case's corners, ledges and pressers) is decided
//! with the openings, in `layout`.
//!
//! Where a case stands: its outside corner at Position X, Y, its underside on z = 0. The board's
//! corner is then a wall and the clearance further in (more where the case grows for a corner
//! column), the board's length along X.

use crate::catalogue::{Addon, Board, Headers, Pins, Press, ADDON_BOARD, AIR_ABOVE, AIR_BELOW, PINS_DOWN};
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
/// How far above the board a screw column ends, and a presser.
pub const FOOT_GAP: f64 = 0.2;
/// The side of the square pad that presses on a part of the board, and of the post under it.
pub const PAD: f64 = 3.0;
/// Where a pad presses on an end's connector, from the board's edge, and where the post under
/// the board stands, beyond the connector's body: typical connectors reach 4.3 to 7 mm in.
pub const PRESS_IN: f64 = 2.0;
pub const POST_IN: f64 = 9.0;
/// The deepest pilot hole, from the column's foot.
pub const DEEPEST_PILOT: f64 = 10.0;
/// How much of the column a pilot hole leaves under the ceiling, so that it never reaches into
/// the top (the review found a pilot as long as its column 0.406 mm into the top).
pub const PILOT_ROOF: f64 = 0.5;
/// How far from a wall's inside a mounting hole may be for its column to be held by that wall.
/// A design rule, not a limit of SolidCraft (which joins a web of any length): a web is as thick
/// as its column, and at 10 mm it is about two columns long. A hole further from every wall is
/// held by a screw from above into its standoff (`Fix::FromAbove`).
pub const REACH: f64 = 10.0;
/// How far inside the cover's outside a web's corner must stay where the wall is round.
const WEB_COVER: f64 = 0.4;
/// A mounting hole under this diameter takes no board screw: a locating pin instead (the Arduino
/// Nano's 1.65 to 1.8 mm holes, the Micro's 1.2). The smallest screw offered is M2.
pub const PIN_BELOW: f64 = 2.0;
/// How much thinner a locating pin is than its hole.
pub const PIN_PLAY: f64 = 0.2;
/// The wall of plastic round a locating pin's hole that its standoff has (on each side).
pub const PIN_STANDOFF_WALL: f64 = 1.1;
/// The least wall round a locating pin where a standoff is narrowed beside a header row: two
/// lines of a 0.4 mm nozzle.
pub const PIN_LEAST_WALL: f64 = 0.8;
/// How far a header row's outer pins' tails lie inside its outline: half the 2.54 mm pitch less
/// half a 0.64 mm square pin.
pub const PIN_INSET: f64 = 0.95;
/// The air a standoff keeps from a header pin's tail.
pub const PIN_AIR: f64 = 0.2;
/// How long a stop in a grown strip is along its wall.
pub const STOP_LENGTH: f64 = 6.0;
/// The shortest a stop is made where a full one has no room: five lines of a 0.4 mm nozzle.
pub const STOP_LEAST: f64 = 2.0;
/// The most mounting holes a list takes.
pub const MOST_HOLES: usize = 8;
/// Two holes' standoffs, columns and what holds them stay this far apart, so that each is a
/// solid of its own (the volumes the plugin's cases check count on it).
pub const APART: f64 = 0.2;

/// The four walls in the order a layout keeps them in.
pub const FRONT: usize = 0;
pub const BACK: usize = 1;
pub const LEFT: usize = 2;
pub const RIGHT: usize = 3;

/// A rectangle on the ground, in world millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

impl Rect {
    /// The area two rectangles share (0 when they do not meet).
    pub fn overlap_area(&self, other: &Rect) -> f64 {
        let w = self.x1.min(other.x1) - self.x0.max(other.x0);
        let h = self.y1.min(other.y1) - self.y0.max(other.y0);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }

    /// Whether two rectangles come nearer than `gap` to each other.
    pub fn near(&self, other: &Rect, gap: f64) -> bool {
        hundredths(self.x0) < hundredths(other.x1 + gap)
            && hundredths(other.x0) < hundredths(self.x1 + gap)
            && hundredths(self.y0) < hundredths(other.y1 + gap)
            && hundredths(other.y0) < hundredths(self.y1 + gap)
    }

    /// The square round a circle.
    pub fn round(x: f64, y: f64, diameter: f64) -> Rect {
        let r = diameter / 2.0;
        Rect { x0: x - r, x1: x + r, y0: y - r, y1: y + r }
    }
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

/// How the board's holes are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoleKind {
    /// Four holes on a rectangle: the first hole's offsets and the two spacings.
    #[default]
    Pattern,
    /// Up to eight holes, each from the board's corner.
    List,
    /// A board without mounting holes: it rests on ledges, held down by pressers.
    None,
}

impl HoleKind {
    pub const ALL: [HoleKind; 3] = [HoleKind::Pattern, HoleKind::List, HoleKind::None];

    /// The name as the dialog offers it.
    pub fn name(&self) -> &'static str {
        match self {
            HoleKind::Pattern => "rectangular pattern",
            HoleKind::List => "list",
            HoleKind::None => "none",
        }
    }

    pub fn from_name(name: &str) -> Option<HoleKind> {
        HoleKind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// Up to eight holes, each (along, across) from the board's corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HoleList {
    pub points: [(f64, f64); MOST_HOLES],
    pub count: usize,
}

impl HoleList {
    /// The list of these holes; none for more than `MOST_HOLES`.
    pub fn new(points: &[(f64, f64)]) -> Option<HoleList> {
        if points.len() > MOST_HOLES {
            return None;
        }
        let mut list = HoleList { count: points.len(), ..HoleList::default() };
        list.points[..points.len()].copy_from_slice(points);
        Some(list)
    }

    pub fn points(&self) -> &[(f64, f64)] {
        &self.points[..self.count]
    }

    /// The list as a dialog shows it: "13.97, 2.54; 15.24, 50.8".
    pub fn text(&self) -> String {
        let holes: Vec<String> = self.points().iter().map(|&(x, y)| format!("{}, {}", shown(x), shown(y))).collect();
        holes.join("; ")
    }
}

/// How a mounting hole holds the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    /// A board screw from below, through floor, standoff and board into a column in the cover
    /// that a wall holds.
    Column(Hold),
    /// No wall within reach for a column: a short screw from above through the board into a
    /// pilot hole in the standoff. Nothing in the cover over it.
    FromAbove,
    /// A hole under `PIN_BELOW`: a locating pin on the standoff, no screw.
    Pin,
}

/// One mounting hole: its number (from 1), where it is on the board, its corner and how it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hole {
    pub number: usize,
    pub x: f64,
    pub y: f64,
    pub corner: Corner,
    pub fix: Fix,
}

/// A column in the cover: over a hole (its number), or in one of the case's corners (none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    pub corner: Corner,
    pub hold: Hold,
    pub hole: Option<usize>,
}

/// What `layout` decides for a board with too few holes, with the openings: none of it for a
/// board whose holes hold both the board and the cover.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Layout {
    /// How much further out each wall stands than the clearance (Front, Back, Left, Right):
    /// room for the corner columns, outside the board's clearance.
    pub grow: [f64; 4],
    /// The columns in the case's corners, by corner: (far along) + 2 (far across).
    pub corner_columns: [bool; 4],
    /// The pressers in the cover, each with a ledge under it in the base, on the Left and the
    /// Right wall: the centre along the wall, from the board's corner.
    pub supports: [[Option<f64>; 2]; 2],
    /// For each end of the board (Left, Right), when its end wall has no room for them or the
    /// end is an overhang nothing may press on: a presser and ledge on the Front and on the Back
    /// wall instead, their centre along the board from its corner.
    pub sides: [Option<f64>; 2],
    /// For a board whose far end its pin rows and an overhang leave no room to press on at the
    /// walls: held there by a pad from the cover's top onto a part on the board (`Board::press`)
    /// and a post under the board below it.
    pub press: [bool; 2],
    /// `corner_column_place` as worked out when the corner columns were chosen (it depends on
    /// the values only, not on the layout): a search, kept so that it is done once.
    pub corner_place: Option<(f64, f64)>,
    /// The walls the way of holding the cover was chosen to grow at (bit per wall, Front 1, Back
    /// 2, Left 4, Right 8), including those whose extra room holds the columns so that they grew
    /// by nothing; 0 when the holes hold the cover.
    pub mask: u8,
}

/// One column's place as the rules see it, in the frame of its own corner: the origin at the
/// inside corner of the walls, both axes pointing into the case.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// True for a place nearer the far end of the length, and of the width.
    pub far_along: bool,
    pub far_across: bool,
    /// The distance from the end wall's inside (along the length) and from the side wall's
    /// inside (across the width).
    pub along: f64,
    pub across: f64,
}

/// A case as asked for: the number fields' values in [`FIELDS`]' order, the board screw and the
/// holes; and its layout, which follows from these and the openings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaseSpec {
    pub values: [f64; FIELDS.len()],
    pub screw: Screw,
    /// The screw's sizes the case was made with, when they are not the table's of today: a
    /// stored case keeps the sizes it was built with, so that a change to the table does not
    /// change a case that is built again. None: the table's.
    pub sizes: Option<ScrewSizes>,
    pub kind: HoleKind,
    /// The holes of `HoleKind::List`.
    pub list: HoleList,
    /// The board chosen from the catalogue (none: Custom): it sets the board's fields.
    pub board: Option<&'static Board>,
    /// For Custom (from a board): the board its fields started from. The case is Custom in every
    /// rule; the board names it and offers its connectors to Add Opening.
    pub from: Option<&'static Board>,
    /// How the pin headers point.
    pub pins: Pins,
    /// What stands on the board or is stacked over it.
    pub addon: Addon,
    /// The walls the case grows at for its corner columns, as a mask of (Front, Back, Left,
    /// Right) bits: kept from Create Case on, so that an opening never moves the board (the
    /// review of 2026-12-05, F2); none: chosen by the rules.
    pub grow_at: Option<u8>,
    /// No board: the board's length and width are the inside's, with no clearance, standoffs,
    /// ledges or pressers; the base's rim is the standoff height high and corner columns hold
    /// the cover.
    pub no_board: bool,
    /// Where the vents are: the Top or a wall; none without vents.
    pub vents: Option<crate::opening::Wall>,
    pub layout: Layout,
}

impl Default for CaseSpec {
    fn default() -> Self {
        CaseSpec {
            values: FIELDS.map(|f| f.default),
            screw: Screw::DEFAULT,
            sizes: None,
            kind: HoleKind::Pattern,
            list: HoleList::default(),
            board: None,
            from: None,
            pins: Pins::Up,
            addon: Addon::None,
            grow_at: None,
            no_board: false,
            vents: None,
            layout: Layout::default(),
        }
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
pub(crate) fn inside_corner(x: f64, y: f64, radius: f64) -> f64 {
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

/// The smallest value on the step from `from` up that `fits`, for a test that, once passed,
/// passes for every larger value: doubling, then halving.
fn smallest_on_step(from: f64, fits: impl Fn(f64) -> bool) -> f64 {
    let at = |h: i64| h as f64 / 100.0;
    let low = hundredths(from);
    if fits(at(low)) {
        return at(low);
    }
    let (mut bad, mut step) = (low, 1);
    let mut good = low + step;
    while !fits(at(good)) {
        bad = good;
        step *= 2;
        good = low + step;
        // the rules make sure it fits somewhere (`corner_column_fits`); a hang is worse than a
        // place too far
        if step > 1 << 20 {
            return at(good);
        }
    }
    while good - bad > 1 {
        let middle = (good + bad) / 2;
        if fits(at(middle)) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    at(good)
}

fn circle(diameter: f64) -> f64 {
    PI * diameter * diameter / 4.0
}

impl CaseSpec {
    getters! {
        board_length => BOARD_LENGTH, board_width => BOARD_WIDTH, board_thickness => BOARD_THICKNESS,
        hole_spacing_along => HOLE_SPACING_ALONG, hole_spacing_across => HOLE_SPACING_ACROSS,
        hole_offset_along => HOLE_OFFSET_ALONG, hole_offset_across => HOLE_OFFSET_ACROSS,
        hole_diameter => HOLE_DIAMETER,
        overhang => OVERHANG, addon_spacing => ADDON_SPACING, addon_height => ADDON_HEIGHT,
        standoff_height => STANDOFF_HEIGHT, room_asked => ROOM_ABOVE, clearance => CLEARANCE,
        wall => WALL, floor => FLOOR, top => TOP, corner_radius => CORNER_RADIUS, joint_gap => JOINT_GAP,
        pos_x => POS_X, pos_y => POS_Y,
        extra_above => EXTRA_ABOVE,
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
        self.layout.corner_place = None;
        self.values[field.index] = value;
        self
    }

    /// The case with its holes given as a list.
    pub fn with_holes(self, points: &[(f64, f64)]) -> CaseSpec {
        CaseSpec { kind: HoleKind::List, list: HoleList::new(points).expect("at most eight holes"), ..self }
    }

    // ---- sizes -------------------------------------------------------------------------

    /// From a wall's inside to the board's edge: the clearance, and the growth for a corner
    /// column (`FRONT`, `BACK`, `LEFT`, `RIGHT`).
    pub fn margin(&self, wall: usize) -> f64 {
        self.clearance() + self.layout.grow[wall] + self.extra(wall)
    }

    /// The extra room the person asked at a wall (FRONT, BACK, LEFT, RIGHT).
    pub fn extra(&self, wall: usize) -> f64 {
        const AT: [usize; 4] = [field::EXTRA_FRONT.index, field::EXTRA_BACK.index, field::EXTRA_LEFT.index, field::EXTRA_RIGHT.index];
        self.values[AT[wall]]
    }

    /// The room above the board: the field's (raised to what the board and its add-on need)
    /// and the extra room above.
    pub fn room_above(&self) -> f64 {
        self.room_asked() + self.extra_above()
    }

    pub fn inside_length(&self) -> f64 {
        self.board_length() + self.margin(LEFT) + self.margin(RIGHT)
    }

    pub fn inside_width(&self) -> f64 {
        self.board_width() + self.margin(FRONT) + self.margin(BACK)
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

    /// Where a column ends: over a hole with a board stacked on spacers above it, on that board
    /// (its screw goes through both boards and a spacer); else just above the board.
    pub fn foot_of(&self, column: &Column) -> f64 {
        if column.hole.is_some() {
            self.column_foot() + self.stack()
        } else {
            self.column_foot()
        }
    }

    pub fn length_of(&self, column: &Column) -> f64 {
        self.ceiling() - self.foot_of(column)
    }

    pub fn pilot_of(&self, column: &Column) -> f64 {
        (self.length_of(column) - PILOT_ROOF).min(DEEPEST_PILOT)
    }

    /// What an end of the board (0 Left, 1 Right) may be pressed on when its walls have no room
    /// for pressers: a part the catalogue names in that half of the board (the ESP32 module's
    /// shield), else the connector on that end's wall, pressed just inside the board's edge, with
    /// the post under the board beyond the connector.
    pub fn press_at(&self, end: usize) -> Option<Press> {
        let board = self.board?;
        let l = self.board_length();
        if let Some(press) = board.press {
            if (press.x > l / 2.0) == (end == 1) {
                return Some(press);
            }
        }
        let wall = if end == 0 { crate::opening::Wall::Left } else { crate::opening::Wall::Right };
        let c = board.connectors.iter().filter(|c| c.wall == wall && !c.under).max_by(|a, b| a.width.partial_cmp(&b.width).expect("numbers"))?;
        let (x, post_x) = if end == 0 { (PRESS_IN, POST_IN) } else { (l - PRESS_IN, l - POST_IN) };
        Some(Press { x, y: c.centre, top: c.bottom + c.height, post_x })
    }

    /// The pads and posts of `Layout::press`: each pad's box on the ground and its foot, and its
    /// post's box (from the floor to the board's underside).
    pub fn press_rects(&self) -> Vec<(Rect, f64, Rect)> {
        let (bx, by) = self.board_corner();
        let h = PAD / 2.0;
        let square = |x: f64, y: f64| Rect { x0: bx + x - h, x1: bx + x + h, y0: by + y - h, y1: by + y + h };
        (0..2)
            .filter(|&end| self.layout.press[end])
            .filter_map(|end| self.press_at(end))
            .map(|p| (square(p.x, p.y), rounded(self.split() + p.top + FOOT_GAP), square(p.post_x, p.y)))
            .collect()
    }

    /// How deep the pilot hole of a screw from above goes into its standoff, from the standoff's
    /// top: the standoff and the floor, less the floor's thinnest.
    pub fn standoff_pilot_depth(&self) -> f64 {
        self.standoff_height() + (self.floor() - THINNEST).max(0.0)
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

    /// The inside on the ground.
    pub fn inside(&self) -> Rect {
        let place = self.footprint();
        let wall = self.wall();
        Rect { x0: place.x0 + wall, x1: place.x1 - wall, y0: place.y0 + wall, y1: place.y1 - wall }
    }

    /// The stops in the base: where the case grew at a wall for its corner columns, the board
    /// could slide the clearance and the growth towards it; a block fused to the floor and the
    /// wall, from the floor to the board's top, fills the grown strip there up to the
    /// clearance from the board's edge, `STOP_LENGTH` long, near the middle of the board's edge
    /// and clear of the pillars, ledges, standoffs and posts in the strip (the review of
    /// 2026-12-05, F1). With the wall: none where nothing is free. Extra room at a wall gets a
    /// stop too, for every board: screws hold a board, but a model without them (and a person
    /// fitting the board) must still find it no more than the clearance from where it belongs.
    pub fn stop_rects(&self) -> Vec<(usize, Rect)> {
        let inside = self.inside();
        let (bx, by) = self.board_corner();
        let (length, width) = (self.board_length(), self.board_width());
        let radius = self.inside_corner_radius();
        let mut obstacles: Vec<Rect> = self.pillar_rects().into_iter().map(|(_, r)| r).collect();
        obstacles.extend(self.supports().into_iter().map(|(wall, u)| self.support_rect(wall, u, self.support_reach_at(wall))));
        obstacles.extend(self.holes().iter().map(|h| {
            let (x, y) = self.hole_centre(h);
            Rect::round(x, y, self.standoff_diameter_of(h))
        }));
        obstacles.extend(self.press_rects().into_iter().map(|(_, _, post)| post));
        let mut stops = Vec::new();
        if self.no_board {
            return Vec::new();
        }
        // extra room is a strip the board could slide into as well, whatever holds it: a board
        // never slides more than the clearance (the coordinator's rule, 2026-12-05)
        for wall in [FRONT, BACK, LEFT, RIGHT] {
            let grow = self.layout.grow[wall] + self.extra(wall);
            // a strip no wider than the stop stands off the wall leaves it no depth (extra room
            // of 0.09 at a wall made a stop of -0.01, whose volume the reply took off and the
            // build added: the ninth review's campaign with seed 21); the board then slides at
            // most STOP_SHY more than the clearance
            if hundredths(grow) <= hundredths(STOP_SHY) {
                continue;
            }
            // the strip, and the wall's straight part along it within the board's edge; the stop
            // stands STOP_SHY off the wall, so that an opening's cut (which reaches just past the
            // wall's inside) never takes a sliver of it (the review of 2026-12-05, N5)
            let shy = STOP_SHY;
            let (strip, lo, hi, along_x) = match wall {
                FRONT => (Rect { x0: inside.x0, x1: inside.x1, y0: inside.y0 + shy, y1: inside.y0 + grow }, bx, bx + length, true),
                BACK => (Rect { x0: inside.x0, x1: inside.x1, y0: inside.y1 - grow, y1: inside.y1 - shy }, bx, bx + length, true),
                LEFT => (Rect { x0: inside.x0 + shy, x1: inside.x0 + grow, y0: inside.y0, y1: inside.y1 }, by, by + width, false),
                _ => (Rect { x0: inside.x1 - grow, x1: inside.x1 - shy, y0: inside.y0, y1: inside.y1 }, by, by + width, false),
            };
            let (w0, w1) = if along_x { (inside.x0, inside.x1) } else { (inside.y0, inside.y1) };
            let blocked: Vec<(f64, f64)> = obstacles
                .iter()
                .filter(|r| r.near(&strip, 0.0))
                .map(|r| if along_x { (r.x0 - APART, r.x1 + APART) } else { (r.y0 - APART, r.y1 + APART) })
                .collect();
            // STOP_LENGTH long where it fits; else shorter, down to STOP_LEAST, between what
            // stands in the strip (a Nano's ledges and corner column leave 3 mm gaps at its ends)
            let mut length = STOP_LENGTH;
            while length >= STOP_LEAST - 1e-9 {
                let half = (length / 2.0).min((hi - lo) / 2.0);
                let (lo, hi) = (lo.max(w0 + radius) + half, hi.min(w1 - radius) - half);
                let found = if hi < lo { None } else { crate::layout::nearest_free(lo, hi, half, &blocked, (lo + hi) / 2.0) };
                if let Some(u) = found {
                    let rect =
                        if along_x { Rect { x0: u - half, x1: u + half, ..strip } } else { Rect { y0: u - half, y1: u + half, ..strip } };
                    stops.push((wall, rect));
                    break;
                }
                length -= 0.5;
            }
        }
        stops
    }

    /// The board's corner in the world.
    pub fn board_corner(&self) -> (f64, f64) {
        (self.pos_x() + self.wall() + self.margin(LEFT), self.pos_y() + self.wall() + self.margin(FRONT))
    }

    /// The first mounting hole of the pattern in the world.
    pub fn first_hole(&self) -> (f64, f64) {
        let (x, y) = self.board_corner();
        (x + self.hole_offset_along(), y + self.hole_offset_across())
    }

    /// A point of the base's underside that no hole is in: under the middle of the front wall.
    pub fn under_front_wall(&self) -> (f64, f64) {
        let place = self.footprint();
        ((place.x0 + place.x1) / 2.0, place.y0 + self.wall() / 2.0)
    }

    /// The component's name: `c1 Case 91 x 62 x 26.6`.
    pub fn name(&self, id: &str) -> String {
        format!("{id} Case {} x {} x {}", shown(self.outside_length()), shown(self.outside_width()), shown(self.outside_height()))
    }

    // ---- the holes and what holds them ----------------------------------------------------

    /// The holes on the board, each (along, across) from its corner, as asked.
    pub fn hole_points(&self) -> Vec<(f64, f64)> {
        match self.kind {
            HoleKind::Pattern => {
                let (x, y) = (self.hole_offset_along(), self.hole_offset_across());
                let (dx, dy) = (self.hole_spacing_along(), self.hole_spacing_across());
                vec![(x, y), (x + dx, y), (x, y + dy), (x + dx, y + dy)]
            }
            HoleKind::List => self.list.points().to_vec(),
            HoleKind::None => Vec::new(),
        }
    }

    /// Whether the holes take locating pins rather than screws.
    pub fn pins(&self) -> bool {
        hundredths(self.hole_diameter()) < hundredths(PIN_BELOW)
    }

    /// The board screws its holes as they are pass (the rule `settled` refuses by): all when
    /// there are no holes or they take locating pins.
    pub fn screws_that_fit(&self) -> Vec<Screw> {
        if self.hole_points().is_empty() || self.pins() {
            return Screw::ALL.to_vec();
        }
        Screw::ALL.into_iter().filter(|s| hundredths(s.nominal()) <= hundredths(self.hole_diameter())).collect()
    }

    pub fn pin_diameter(&self) -> f64 {
        self.hole_diameter() - PIN_PLAY
    }

    /// The standoff under each hole: the screw's, or round a locating pin.
    pub fn standoff_diameter(&self) -> f64 {
        if self.pins() {
            self.hole_diameter() + 2.0 * PIN_STANDOFF_WALL
        } else {
            self.screw_sizes().standoff
        }
    }

    /// The standoff under one hole: narrowed to keep 0.2 mm clear of the pins of a header row
    /// beside it (under the board: the rows less 0.95 mm at each side, the outer pins' 0.64 mm
    /// square tails at 2.54 mm pitch; headers down: the rows, their plastic under the board), but
    /// no thinner than its hole and 1.1 mm of wall.
    pub fn standoff_diameter_of(&self, hole: &Hole) -> f64 {
        let full = self.standoff_diameter();
        let inset = if self.pins == Pins::Down { 0.0 } else { PIN_INSET };
        let least = self.least_standoff_diameter();
        let mut d = full;
        for z in self.rows() {
            let (x0, x1, y0, y1) = (z.x0 + inset, z.x1 - inset, z.y0 + inset, z.y1 - inset);
            let dx = (x0 - hole.x).max(hole.x - x1).max(0.0);
            let dy = (y0 - hole.y).max(hole.y - y1).max(0.0);
            let room = 2.0 * ((dx * dx + dy * dy).sqrt() - PIN_AIR);
            if room < d {
                d = (room * 100.0).floor() / 100.0;
            }
        }
        d.max(least)
    }

    /// The thinnest a standoff is narrowed to beside a header row: round a screw's clearance
    /// hole 1.1 mm of wall, round a locating pin 0.8 mm (the review of 2026-12-05, S3: the
    /// Nano's pin standoffs stood in its rows' plastic with headers down).
    pub fn least_standoff_diameter(&self) -> f64 {
        if self.pins() {
            self.pin_diameter() + 2.0 * PIN_LEAST_WALL
        } else {
            self.screw_sizes().clearance + 2.0 * PIN_STANDOFF_WALL
        }
    }

    /// A place on the board in the frame of the corner it is nearest (the near one when it is
    /// half way).
    pub fn corner_of(&self, x: f64, y: f64) -> Corner {
        let (l, w) = (self.board_length(), self.board_width());
        let far_along = hundredths(l - x) < hundredths(x);
        let far_across = hundredths(w - y) < hundredths(y);
        Corner {
            far_along,
            far_across,
            along: if far_along { l - x + self.margin(RIGHT) } else { x + self.margin(LEFT) },
            across: if far_across { w - y + self.margin(BACK) } else { y + self.margin(FRONT) },
        }
    }

    /// The board's holes, each with how it is held.
    pub fn holes(&self) -> Vec<Hole> {
        let mut no_extra = *self;
        for f in [&field::EXTRA_FRONT, &field::EXTRA_BACK, &field::EXTRA_LEFT, &field::EXTRA_RIGHT] {
            no_extra.values[f.index] = 0.0;
        }
        self.hole_points()
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| {
                let corner = self.corner_of(x, y);
                // how a column is held is chosen as without extra room: a block or web then
                // reaches across the strip, and the board's openings, laid out for that, still
                // fit (the review of 2026-12-05, N4)
                let fix = if self.pins() {
                    Fix::Pin
                } else {
                    match self.hold(&no_extra.corner_of(x, y)) {
                        Some(hold) => Fix::Column(hold),
                        None => Fix::FromAbove,
                    }
                };
                Hole { number: i + 1, x, y, corner, fix }
            })
            .collect()
    }

    /// What holds a column at this place, or nothing when no wall is within reach.
    pub fn hold(&self, corner: &Corner) -> Option<Hold> {
        let reach = REACH + 1e-9;
        match (corner.along <= reach, corner.across <= reach) {
            (true, true) => Some(Hold::CornerBlock),
            (true, false) => Some(Hold::WebToEndWall),
            (false, true) => Some(Hold::WebToSideWall),
            (false, false) => None,
        }
    }

    /// Where a corner column stands from both walls of its corner, and the side of the square
    /// pillar under it in the base: the column clears the lip by the gap and the round inside
    /// corner, and no corner of its block or pillar comes near the outside where the corner is
    /// round. On the step.
    pub fn corner_column_place(&self) -> (f64, f64) {
        if let Some(place) = self.layout.corner_place {
            return place;
        }
        let screw = self.screw_sizes();
        let inner = self.inside_corner_radius();
        let least = screw.column / 2.0 + self.joint_gap();
        let block_fits = |d: f64| {
            let corner = Corner { far_along: false, far_across: false, along: d, across: d };
            inside_corner(d, d, inner) >= least - 1e-9 && self.boxes_covered(&self.hold_boxes(&corner, Hold::CornerBlock))
        };
        let d = smallest_on_step(step_up(least), block_fits);
        let pillar_fits = |p: f64| {
            let corner = Corner { far_along: false, far_across: false, along: p, across: p };
            self.boxes_covered(&self.hold_boxes(&corner, Hold::CornerBlock))
        };
        let p = smallest_on_step(step_up(d + screw.standoff / 2.0), pillar_fits);
        (d, p)
    }

    /// Whether a corner column could stand in this case's corners: the boxes of its block and
    /// pillar begin beside the square left out at the corner (`corner_cut`), and those first
    /// corners must not come near the outside, however far the boxes reach.
    fn corner_column_fits(&self) -> bool {
        let far = 1000.0;
        let corner = Corner { far_along: false, far_across: false, along: far, across: far };
        self.boxes_covered(&self.hold_boxes(&corner, Hold::CornerBlock))
    }

    /// Whether no corner of these boxes (in a corner's frame) comes nearer than `WEB_COVER` to
    /// the cover's outside: a box corner that pokes through the round wall would show outside.
    /// The boxes end on the walls' flat inside lines, which lie in the wall where it is round.
    fn boxes_covered(&self, boxes: &[[f64; 4]]) -> bool {
        // (asked for each step of a corner column's place, without allocating: two boxes count
        // as one unit of the dialog hook's budget, by the fuel they take)
        crate::budget::spend((boxes.len() as u64).div_ceil(2));
        let (wall, radius) = (self.wall(), self.corner_radius());
        boxes.iter().all(|&[a0, a1, b0, b1]| {
            [(a0, b0), (a0, b1), (a1, b0)].iter().all(|&(a, b)| inside_corner(a + wall, b + wall, radius) >= WEB_COVER - 1e-9)
        })
    }

    /// The corner column in corner `index` ((far along) + 2 (far across)).
    pub fn corner_column(&self, index: usize) -> Corner {
        let (d, _) = self.corner_column_place();
        Corner { far_along: index & 1 == 1, far_across: index & 2 == 2, along: d, across: d }
    }

    /// The columns in the cover: over the holes a wall holds, then in the case's corners.
    pub fn columns(&self) -> Vec<Column> {
        self.columns_of(&self.holes())
    }

    /// The columns, given the case's holes (`holes`).
    pub(crate) fn columns_of(&self, holes: &[Hole]) -> Vec<Column> {
        let place = if self.layout.corner_columns.contains(&true) { Some(self.corner_column_place()) } else { None };
        let mut columns: Vec<Column> = holes
            .iter()
            .filter_map(|h| match h.fix {
                Fix::Column(hold) => Some(Column { corner: h.corner, hold, hole: Some(h.number) }),
                _ => None,
            })
            .collect();
        for index in 0..4 {
            if self.layout.corner_columns[index] {
                let (d, _) = place.expect("found above");
                let corner = Corner { far_along: index & 1 == 1, far_across: index & 2 == 2, along: d, across: d };
                columns.push(Column { corner, hold: Hold::CornerBlock, hole: None });
            }
        }
        columns
    }

    /// The screws that hold the cover: one in each column.
    pub fn cover_screws(&self) -> usize {
        self.columns().len()
    }

    /// The screws that hold the board: from below into a column, or from above into a standoff.
    pub fn board_screws(&self) -> usize {
        self.holes().iter().filter(|h| h.fix != Fix::Pin).count()
    }

    /// A place in a corner's frame, in the world.
    pub fn world(&self, corner: &Corner, a: f64, b: f64) -> (f64, f64) {
        let inside = self.inside();
        let x = if corner.far_along { inside.x1 - a } else { inside.x0 + a };
        let y = if corner.far_across { inside.y1 - b } else { inside.y0 + b };
        (x, y)
    }

    /// A box in a corner's frame (along from, to, across from, to), in the world.
    pub fn world_rect(&self, corner: &Corner, [a0, a1, b0, b1]: [f64; 4]) -> Rect {
        let (xa, ya) = self.world(corner, a0, b0);
        let (xb, yb) = self.world(corner, a1, b1);
        Rect { x0: xa.min(xb), x1: xa.max(xb), y0: ya.min(yb), y1: ya.max(yb) }
    }

    /// A column's centre in the world.
    pub fn column_centre(&self, column: &Column) -> (f64, f64) {
        self.world(&column.corner, column.corner.along, column.corner.across)
    }

    /// A hole's centre in the world.
    pub fn hole_centre(&self, hole: &Hole) -> (f64, f64) {
        let (bx, by) = self.board_corner();
        (bx + hole.x, by + hole.y)
    }

    /// How much of a corner block is left out at the very corner where the inside is round:
    /// a square of this side, which lies wholly in the wall. The block is then two boxes, each
    /// reaching one wall beside the square, so that no box corner comes near the outside.
    fn corner_cut(&self) -> f64 {
        0.25 * self.inside_corner_radius()
    }

    /// The boxes of a hold, in its corner's frame: (along from, to, across from, to).
    pub(crate) fn hold_boxes(&self, corner: &Corner, hold: Hold) -> Vec<[f64; 4]> {
        let half = self.screw_sizes().column / 2.0;
        let cut = self.corner_cut();
        match hold {
            Hold::CornerBlock if cut > 0.0 => {
                vec![[0.0, corner.along, cut, corner.across], [cut, corner.along, 0.0, corner.across]]
            }
            Hold::CornerBlock => vec![[0.0, corner.along, 0.0, corner.across]],
            Hold::WebToEndWall => vec![[0.0, corner.along, corner.across - half, corner.across + half]],
            Hold::WebToSideWall => vec![[corner.along - half, corner.along + half, 0.0, corner.across]],
        }
    }

    /// The webs and corner blocks as boxes in the world, from [`CaseSpec::web_bottom`] to the
    /// ceiling.
    pub fn hold_rects(&self) -> Vec<Rect> {
        self.columns().iter().flat_map(|c| self.hold_boxes(&c.corner, c.hold).into_iter().map(move |b| (c.corner, b))).map(|(corner, b)| self.world_rect(&corner, b)).collect()
    }

    /// Where each box of [`CaseSpec::hold_rects`] ends below: at [`CaseSpec::web_bottom`], or as
    /// much higher as its column ends on a board stacked over the board (the box stands over
    /// the boards' corners).
    pub fn hold_bottoms(&self) -> Vec<f64> {
        self.columns()
            .iter()
            .flat_map(|c| {
                let bottom = self.web_bottom() + self.foot_of(c) - self.column_foot();
                self.hold_boxes(&c.corner, c.hold).into_iter().map(move |_| bottom)
            })
            .collect()
    }

    /// The pillars under the corner columns in the base, as boxes in the world, from the floor
    /// to the split, with the corner each stands in.
    pub fn pillar_rects(&self) -> Vec<(usize, Rect)> {
        if !self.layout.corner_columns.contains(&true) {
            return Vec::new();
        }
        let (_, p) = self.corner_column_place();
        let mut rects = Vec::new();
        for index in (0..4).filter(|&i| self.layout.corner_columns[i]) {
            let corner = Corner { along: p, across: p, ..self.corner_column(index) };
            for b in self.hold_boxes(&corner, Hold::CornerBlock) {
                rects.push((index, self.world_rect(&corner, b)));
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

    /// What the countersink's cone takes beyond the plain hole.
    fn cone(&self) -> f64 {
        let screw = self.screw_sizes();
        let (depth, wide, narrow) = (self.countersink_depth(), screw.countersink / 2.0, screw.clearance / 2.0);
        PI * depth / 3.0 * (wide * wide + wide * narrow + narrow * narrow) - PI * narrow * narrow * depth
    }

    /// The base's volume in mm³, as SolidCraft measures the built body (the plugin's cases hold
    /// the build to it). It counts on what the rules ensure: standoffs that stand clear of the
    /// walls and of each other, a countersink no deeper than the floor.
    pub fn base_volume(&self) -> f64 {
        let screw = self.screw_sizes();
        let outside = rounded_area(self.outside_length(), self.outside_width(), self.corner_radius());
        let inside = rounded_area(self.inside_length(), self.inside_width(), self.inside_corner_radius());
        let mut volume = outside * self.floor()
            + (outside - inside) * (self.standoff_height() + self.board_thickness())
            + self.band_area(self.lip_width()) * LIP_HEIGHT;
        for hole in self.holes() {
            volume += circle(self.standoff_diameter_of(&hole)) * self.standoff_height();
            volume += match hole.fix {
                Fix::Column(_) => -circle(screw.clearance) * (self.floor() + self.standoff_height()) - self.cone(),
                Fix::FromAbove => -circle(screw.pilot) * self.standoff_pilot_depth(),
                Fix::Pin => circle(self.pin_diameter()) * self.board_thickness(),
            };
        }
        let pillars = self.layout.corner_columns.iter().filter(|&&c| c).count() as f64;
        let (_, p) = if pillars > 0.0 { self.corner_column_place() } else { (0.0, 0.0) };
        let radius = self.inside_corner_radius();
        volume += pillars
            * ((p * p - wall_in_box(p, p, radius)) * (self.split() - self.floor()) - circle(screw.clearance) * self.split() - self.cone());
        for (wall, _) in self.supports() {
            volume += self.support_reach_at(wall) * SUPPORT_WIDTH * self.standoff_height();
        }
        // the posts, as one where they meet (on a board as short as the QT Py the two ends'
        // posts overlap: counted twice, the reply said 1.7 to 3.9 mm³ more than the base has,
        // the ninth review's campaigns)
        let posts: Vec<Rect> = self.press_rects().into_iter().map(|(_, _, post)| post).collect();
        let shared: f64 = posts.iter().enumerate().flat_map(|(i, a)| posts[i + 1..].iter().map(move |b| a.overlap_area(b))).sum();
        volume += (posts.len() as f64 * PAD * PAD - shared) * self.standoff_height();
        volume += self.stop_rects().iter().map(|(_, r)| (r.x1 - r.x0) * (r.y1 - r.y0)).sum::<f64>() * (self.split() - self.floor());
        volume
    }

    /// The cover's volume in mm³, as SolidCraft measures the built body.
    pub fn cover_volume(&self) -> f64 {
        let screw = self.screw_sizes();
        let outside = rounded_area(self.outside_length(), self.outside_width(), self.corner_radius());
        let inside = rounded_area(self.inside_length(), self.inside_width(), self.inside_corner_radius());
        let radius = self.inside_corner_radius();
        let half = screw.column / 2.0;
        let columns = self.columns();
        // each hold's area in the hollow: its boxes less the wall they stand in and less the
        // part of the column they share
        let mut holds = 0.0;
        for column in &columns {
            let (a, b) = (column.corner.along, column.corner.across);
            let high = self.ceiling() - self.web_bottom() - (self.foot_of(column) - self.column_foot());
            holds += high * match column.hold {
                Hold::CornerBlock => a * b - wall_in_box(a, b, radius) - circle(screw.column) / 4.0,
                Hold::WebToEndWall => {
                    screw.column * a - (wall_in_box(a, b + half, radius) - wall_in_box(a, b - half, radius)) - circle(screw.column) / 2.0
                }
                Hold::WebToSideWall => {
                    screw.column * b - (wall_in_box(a + half, b, radius) - wall_in_box(a - half, b, radius)) - circle(screw.column) / 2.0
                }
            };
        }
        let column_volume: f64 =
            columns.iter().map(|c| circle(screw.column) * self.length_of(c) - circle(screw.pilot) * self.pilot_of(c)).sum();
        let pads = self.press_rects();
        // two pads that meet are one where they share (as the posts in the base)
        let shared: f64 = pads.iter().enumerate().flat_map(|(i, (a, fa, _))| pads[i + 1..].iter().map(move |(b, fb, _)| a.overlap_area(b) * (self.ceiling() - fa.max(*fb)))).sum();
        let pad: f64 = pads.iter().map(|(_, foot, _)| PAD * PAD * (self.ceiling() - foot)).sum::<f64>() - shared;
        let pressers: f64 = self
            .supports()
            .iter()
            .map(|&(wall, _)| {
                SUPPORT_WIDTH
                    * ((self.support_reach_at(wall) - self.joint_gap()) * (self.ceiling() - self.column_foot())
                        + self.joint_gap() * (self.ceiling() - self.web_bottom()))
            })
            .sum();
        outside * self.top() + (outside - inside) * self.room_above() - self.band_area(self.lip_width() + self.joint_gap()) * GROOVE_DEPTH
            + column_volume
            + pad
            + holds
            + pressers
    }

    // ---- ledges and pressers -----------------------------------------------------------------

    /// How far a presser and a ledge reach from their wall: to the board's edge, and
    /// `SUPPORT_HOLD` and the clearance beyond it, so that a board slid the clearance away
    /// still lies `SUPPORT_HOLD` on it. Both end walls have the same margin unless one grew.
    /// Never past the middle between its wall and the one opposite: with a large clearance
    /// round a small board the two would cross, and the reply's volumes would count the
    /// crossing twice (the review of 2026-12-05, F3b: a board 11.31 long with clearance 10).
    pub fn support_reach_at(&self, wall: usize) -> f64 {
        let between = if wall == LEFT || wall == RIGHT { self.inside_length() } else { self.inside_width() };
        (self.margin(wall) + SUPPORT_HOLD + self.clearance()).min(between / 2.0)
    }

    /// The pressers and ledges: the wall and the centre along it from the board's corner.
    pub fn supports(&self) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        for (end, wall) in [(0, LEFT), (1, RIGHT)] {
            for u in self.layout.supports[end].iter().flatten() {
                out.push((wall, *u));
            }
            if let Some(x) = self.layout.sides[end] {
                out.push((FRONT, x));
                out.push((BACK, x));
            }
        }
        out
    }

    /// A support's box on the ground, from its wall's inside to its reach.
    pub fn support_rect(&self, wall: usize, u: f64, reach: f64) -> Rect {
        let inside = self.inside();
        let (bx, by) = self.board_corner();
        let h = SUPPORT_WIDTH / 2.0;
        match wall {
            LEFT => Rect { x0: inside.x0, x1: inside.x0 + reach, y0: by + u - h, y1: by + u + h },
            RIGHT => Rect { x0: inside.x1 - reach, x1: inside.x1, y0: by + u - h, y1: by + u + h },
            FRONT => Rect { x0: bx + u - h, x1: bx + u + h, y0: inside.y0, y1: inside.y0 + reach },
            _ => Rect { x0: bx + u - h, x1: bx + u + h, y0: inside.y1 - reach, y1: inside.y1 },
        }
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
        let hole = self.hole_diameter() / 2.0;
        if self.pins() {
            return step_up(hole.max(self.standoff_diameter() / 2.0 - c));
        }
        step_up(hole.max(screw.clearance / 2.0).max(screw.standoff / 2.0 - c).max(screw.column / 2.0 + self.joint_gap() - c))
    }

    /// What the holes are, in a refusal: "M3 screws", "locating pins".
    fn held_by(&self) -> String {
        if self.pins() {
            "locating pins".into()
        } else {
            format!("{} screws", self.screw.name())
        }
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
        let inner = spec.inside_corner_radius();
        // The board's corners are taken as square (the makers' drawings give some boards round
        // corners, but no field says so yet): a round inside corner must leave them free.
        if !spec.no_board && inner > spec.squarest_inside_radius() + 1e-9 {
            return Some("board");
        }
        // a case whose holes do not hold the cover gets corner columns (`layout`)
        if !spec.cover_held() && !spec.corner_column_fits() {
            return Some("columns");
        }
        for hole in spec.holes() {
            // the standoff does not stand in the round wall, and the column clears the lip there
            // by the gap (see `nearest_hole`)
            let room = inside_corner(hole.corner.along, hole.corner.across, inner);
            if room < spec.standoff_diameter() / 2.0 - 1e-9 {
                return Some("columns");
            }
            if let Fix::Column(hold) = hole.fix {
                if room < screw.column / 2.0 + spec.joint_gap() - 1e-9 || !spec.boxes_covered(&spec.hold_boxes(&hole.corner, hold)) {
                    return Some("columns");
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

    /// The board choice as the dialog shows it: a board, "Custom (from ...)" or Custom.
    pub fn board_choice(&self) -> String {
        if self.no_board {
            return crate::catalogue::NO_BOARD.to_string();
        }
        match (self.board, self.from) {
            (Some(b), _) => b.choice(),
            (None, Some(f)) => f.custom_from(),
            (None, None) => crate::catalogue::CUSTOM.to_string(),
        }
    }

    /// The case with every length rounded to the step (0.01 mm).
    /// The case with its board's numbers in the fields the board sets: the outline (with the
    /// overhang), the thickness where the maker gives it, the holes. A field the board sets is
    /// greyed in the dialog, and its value there is not the person's.
    pub fn board_applied(&self) -> CaseSpec {
        if self.no_board {
            // the inside's size only: no clearance round it, no thickness, no holes or headers
            let mut spec = CaseSpec { board: None, from: None, kind: HoleKind::None, list: HoleList::default(), pins: Pins::None, addon: Addon::None, ..*self };
            for f in [&field::CLEARANCE, &field::BOARD_THICKNESS, &field::OVERHANG] {
                spec.values[f.index] = 0.0;
            }
            return spec;
        }
        let Some(board) = self.board else { return *self };
        let mut spec = *self;
        spec.layout.corner_place = None;
        spec.values[field::BOARD_LENGTH.index] = rounded(board.whole_length());
        spec.values[field::BOARD_WIDTH.index] = board.width;
        if let Some(thickness) = board.thickness {
            spec.values[field::BOARD_THICKNESS.index] = thickness;
        }
        spec.values[field::OVERHANG.index] = board.overhang;
        if board.holes.is_empty() {
            spec.kind = HoleKind::None;
            spec.list = HoleList::default();
        } else {
            spec.kind = HoleKind::List;
            spec.values[field::HOLE_DIAMETER.index] = board.hole_diameter;
            let used: Vec<(f64, f64)> = board.holes.iter().copied().filter(|&h| !spec.hole_by_a_header(h)).collect();
            if used.is_empty() {
                spec.kind = HoleKind::None;
                spec.list = HoleList::default();
            } else {
                spec.list = HoleList::new(&used).expect("a catalogue board has at most eight holes");
            }
        }
        spec
    }

    /// Whether the column over a board's hole (or the head of a screw from above) would come
    /// down on a header row beside it: its circle and 0.2 mm of air reach the row's plastic
    /// (headers up) or its pins' tails (headers down); or the thinnest standoff under it would
    /// reach the pins' tails (headers up) or the row's plastic (headers down). Such a hole is left without a screw; the
    /// reply says so. Not with a board stacked over the board: the columns end on that.
    pub fn hole_by_a_header(&self, (x, y): (f64, f64)) -> bool {
        let Some(board) = self.board else { return false };
        if self.addon.stacked() {
            return false;
        }
        if board.hole_diameter < PIN_BELOW {
            // a locating pin: nothing over it; the thinnest standoff under it must keep clear
            // of the row's plastic (headers down) or its pins' tails (headers up)
            let spec = self.with(&field::HOLE_DIAMETER, board.hole_diameter);
            let inset = if self.pins == Pins::Down { 0.0 } else { PIN_INSET };
            let under = spec.least_standoff_diameter() / 2.0 + PIN_AIR;
            return self.rows().iter().any(|z| {
                let dx = (z.x0 + inset - x).max(x - z.x1 + inset).max(0.0);
                let dy = (z.y0 + inset - y).max(y - z.y1 + inset).max(0.0);
                (dx * dx + dy * dy).sqrt() < under - 1e-9
            });
        }
        let screw = if board.screws_that_fit().contains(&self.screw) { self.screw } else { board.screw() };
        let reach = screw.sizes().column / 2.0 + PIN_AIR;
        // under the board, the thinnest standoff the screw takes (headers down: their plastic)
        let under = screw.sizes().clearance / 2.0 + PIN_STANDOFF_WALL + PIN_AIR;
        let distance = |inset: f64| {
            self.rows()
                .iter()
                .map(|z| {
                    let dx = (z.x0 + inset - x).max(x - z.x1 + inset).max(0.0);
                    let dy = (z.y0 + inset - y).max(y - z.y1 + inset).max(0.0);
                    (dx * dx + dy * dy).sqrt()
                })
                .fold(f64::MAX, f64::min)
        };
        let (above, below) = if self.pins == Pins::Down { (PIN_INSET, 0.0) } else { (0.0, PIN_INSET) };
        distance(above) < reach || distance(below) < under
    }

    /// Whether the board has pin rows that stand where pressers, ledges and posts may not.
    pub fn rows(&self) -> &'static [crate::catalogue::Zone] {
        match self.board {
            Some(board) if self.pins != Pins::None && board.headers != Headers::None => board.rows,
            _ => &[],
        }
    }

    /// How far above the board's top a stacked add-on's board ends: its spacing and its board.
    pub fn stack(&self) -> f64 {
        if self.addon.stacked() {
            self.addon_spacing() + ADDON_BOARD
        } else {
            0.0
        }
    }

    /// The room the board's own parts and the add-on need above the board.
    pub fn room_needed(&self) -> f64 {
        let board = self.board.map_or(0.0, |b| b.least_room(self.board_thickness()));
        let addon = match self.addon {
            Addon::None => 0.0,
            a if a.stacked() => self.stack() + (self.addon_height() + AIR_ABOVE).max(field::ROOM_ABOVE.min),
            _ => self.addon_height() + AIR_ABOVE,
        };
        step_up(board.max(addon))
    }

    /// The least standoff: what hangs under the board (its maker's tallest part, a connector
    /// there, the pins of headers) and air; for a board of one's own, the pins of headers that
    /// point down.
    pub fn standoff_needed(&self) -> f64 {
        match self.board {
            Some(board) => board.least_standoff(self.pins, self.board_thickness()),
            None if self.pins == Pins::Down => step_up(PINS_DOWN + AIR_BELOW),
            None => field::STANDOFF_HEIGHT.min,
        }
    }

    /// The rules of the board chosen from the catalogue, its headers and the add-on; and the room
    /// above the board raised to what they need (a value below it is not refused: the cover is
    /// made as high as they need, and the reply says so).
    fn catalogue_rules(&mut self) -> Result<(), Refusal> {
        let named = self.board.map_or_else(|| "this board".to_string(), |b| format!("the {}", b.name));
        if let Some(board) = self.board {
            // a screw the board's holes do not pass: the largest that does (a script's run gets
            // the field's default, which the dialog narrows; the reply says so)
            let fit = board.screws_that_fit();
            if !board.holes.is_empty() && !self.pins() && !fit.contains(&self.screw) && !fit.is_empty() {
                self.screw = board.screw();
                self.sizes = None;
            }
            let offered = board.pins_offered();
            if !offered.contains(&self.pins) {
                let names: Vec<String> = offered.iter().map(|p| p.name().to_string()).collect();
                return Err(Refusal {
                    field: Pins::KEY,
                    message: format!(
                        "{} {} is not offered for {named}: its headers are soldered on its top by its maker: use {}.",
                        Pins::TITLE,
                        self.pins.name(),
                        crate::opening::or_list(&names)
                    ),
                });
            }
        }
        if let Err(why) = self.addon.fits(self.board, self.board_screws() >= 2) {
            let offered: Vec<String> =
                Addon::ALL.iter().filter(|a| a.fits(self.board, self.board_screws() >= 2).is_ok()).map(|a| a.name().to_string()).collect();
            return Err(Refusal {
                field: Addon::KEY,
                message: format!("{} {} is not offered for {named} ({why}): use {}.", Addon::TITLE, self.addon.name(), offered.join(", ")),
            });
        }
        // below what the add-on needs between the boards: raised to it, as Room above the board
        if self.addon.stacked() && hundredths(self.addon_spacing()) < hundredths(self.addon.least_spacing()) {
            self.values[field::ADDON_SPACING.index] = self.addon.least_spacing();
        }
        let room = self.room_needed();
        if hundredths(room) > hundredths(field::ROOM_ABOVE.max) {
            let over = room - field::ROOM_ABOVE.max;
            let largest = step_down(self.addon_height() - over).max(0.0);
            return Err(field::ADDON_HEIGHT.refuse(
                self.addon_height(),
                &format!("too large for a cover at most {} mm above the board", shown(field::ROOM_ABOVE.max)),
                &range_text(0.0, largest),
            ));
        }
        // below what hangs under the board or the pins of headers that point down: raised to it
        let least = self.standoff_needed();
        if hundredths(least) > hundredths(field::STANDOFF_HEIGHT.max) {
            return Err(field::STANDOFF_HEIGHT.refuse(self.standoff_height(), "too small for what hangs under the board", &range_text(least, least)));
        }
        if hundredths(self.standoff_height()) < hundredths(least) {
            self.values[field::STANDOFF_HEIGHT.index] = least;
        }
        if hundredths(self.room_asked()) < hundredths(room) {
            self.values[field::ROOM_ABOVE.index] = room;
        }
        Ok(())
    }

    pub fn rounded(&self) -> CaseSpec {
        let mut list = self.list;
        for point in list.points.iter_mut() {
            *point = (rounded(point.0), rounded(point.1));
        }
        CaseSpec { values: self.values.map(rounded), list, ..*self }
    }

    /// The case as it is built: every length rounded to the step first, then every refusal,
    /// decided before anything is built: each field's range in the dialog's order, then the
    /// rules that tie fields together. The layout is decided later, with the openings.
    pub fn settled(&self) -> Result<CaseSpec, Refusal> {
        let refusal = match self.settled_as_given() {
            Ok(spec) => return Ok(spec),
            Err(refusal) => refusal,
        };
        // (a refusal's suggestions searched for only while the dialog hook's budget lasts)
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        // a board of the catalogue sets its fields, which the dialog greys: a refusal of one of
        // them is told as the clearance or the screw that would do (the review of 2026-12-05, S2)
        let Some(board) = self.board else { return Err(refusal) };
        let set = [
            field::BOARD_LENGTH.key, field::BOARD_WIDTH.key, field::OVERHANG.key, field::HOLE_DIAMETER.key, field::HOLES_KEY, field::HOLE_LIST_KEY,
            field::HOLE_SPACING_ALONG.key, field::HOLE_SPACING_ACROSS.key, field::HOLE_OFFSET_ALONG.key, field::HOLE_OFFSET_ACROSS.key,
        ];
        let thickness_set = refusal.field == field::BOARD_THICKNESS.key && board.thickness.is_some();
        if !set.contains(&refusal.field) && !thickness_set {
            return Err(refusal);
        }
        let why = refusal.message.split(": use ").next().unwrap_or(&refusal.message).to_string();
        let mut why_lower = why.clone();
        if let Some(first) = why_lower.get(0..1) {
            why_lower = first.to_lowercase() + &why_lower[1..];
        }
        let c = field::CLEARANCE;
        // what does is what builds: settled, and laid out with the board's own openings (the
        // review of 2026-12-05, S2: the least clearance settled was refused at the Pico's USB)
        let builds = |spec: CaseSpec| crate::budget::plainly(|| spec.settled_as_given().is_ok_and(|s| s.layout(&board.openings(s.board_thickness())).is_ok()));
        let settles = |h: i64| self.with(&c, h as f64 / 100.0).settled_as_given().is_ok();
        let works = |h: i64| builds(self.with(&c, h as f64 / 100.0));
        let top = hundredths(c.max);
        if hundredths(self.clearance()) < top && settles(top) {
            // the least clearance that settles, above the one asked
            let (mut bad, mut good) = (hundredths(self.clearance()), top);
            while good - bad > 1 {
                let mid = (bad + good) / 2;
                if settles(mid) { good = mid } else { bad = mid }
            }
            // then the least from there on that builds with the board's openings: steps that
            // double (0.05, 0.1, 0.2, ...) to the first that builds, then halving back to the
            // hundredth (in steps of 0.05 to the top it was up to 200 layouts, and ran the dialog
            // hook out of fuel at clearance 0.3: the tenth review). What is said builds; one a
            // little smaller may too, where building is not the same all along the range.
            let refuse = |least: i64| Err(c.refuse(self.clearance(), &format!("too small for the holes of the {} ({why_lower})", board.name), &range_text(least as f64 / 100.0, c.max)));
            // in the dialog hook within a part of its budget (each try is a layout: the tenth
            // review, a Nano Every at clearance 0.3 with vents took 14 million fuel to find that
            // none builds); where it runs out, the least that settles is said, and the command's
            // run, unlimited, says what builds
            let roughly = || {
                Err(c.refuse(
                    self.clearance(),
                    &format!("too small for the holes of the {} ({why_lower})", board.name),
                    &format!("{} mm or more (whether the board can then be held with its openings is worked out when the command runs)", shown(good as f64 / 100.0)),
                ))
            };
            let limit = if crate::budget::limited() { SEARCH_BUDGET } else { u64::MAX };
            let (found, _) = crate::budget::within(limit, || {
                let (mut bad, mut at, mut step) = (good - 1, good, 5);
                while at <= top && !works(at) {
                    if crate::budget::out() {
                        return None;
                    }
                    bad = at;
                    at = if at == top { top + 1 } else { (at + step).min(top) };
                    step *= 2;
                }
                if at > top {
                    return Some(None);
                }
                let mut good = at;
                while good - bad > 1 && !crate::budget::out() {
                    let mid = (bad + good) / 2;
                    if works(mid) { good = mid } else { bad = mid }
                }
                Some(Some(good))
            });
            match found {
                None => return roughly(),
                Some(Some(least)) => return refuse(least),
                Some(None) => {}
            }
        }
        let smaller: Vec<&str> = board.screws_that_fit().into_iter().filter(|s| s.nominal() < self.screw.nominal() && builds(CaseSpec { screw: *s, sizes: None, ..*self })).map(|s| s.name()).collect();
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        if !smaller.is_empty() {
            return Err(Refusal {
                field: field::BOARD_SCREW_KEY,
                message: format!("{} {} is too large for the holes of the {} ({why_lower}): use {}.", field::BOARD_SCREW_TITLE, self.screw.name(), board.name, smaller.join(" or ")),
            });
        }
        Err(Refusal { field: refusal.field, message: format!("{why}: the {} cannot be held this way; choose {} to change its numbers.", board.name, board.custom_from()) })
    }

    /// `settled` without the search for a clearance or screw that would do: the same answer, a
    /// plainer refusal (the dialog hook's trials, which show only the refusal's first sentence).
    pub fn settled_as_given(&self) -> Result<CaseSpec, Refusal> {
        // (the dialog hook's budget spent: the hook takes the answer as unknown; a board with
        // many holes asks dear rules of each, the tenth review's GIGA)
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        let mut spec = CaseSpec { layout: Layout::default(), ..self.board_applied().rounded() };
        for field in &FIELDS {
            // no board: what it would set is not the person's
            if spec.no_board && [field::CLEARANCE.key, field::BOARD_THICKNESS.key, field::OVERHANG.key].contains(&field.key) {
                continue;
            }
            if let Err(refusal) = field.check(spec.value(field)) {
                // Out of its own range: if the nearest value in it is refused too, by the rules
                // that tie it to the other fields, their range is the one to give (a spacing of
                // 395 on a 400 board, told 8 to 390, was refused again at 390).
                // Either end may be narrowed (a wall of 1.7 is too thin for a gap of 0.32), so
                // the nearest end is asked first, then the other; the board hole's range has a
                // gap in it (pins under 2 mm, screws from their size up).
                let value = spec.value(field);
                if value.is_finite() {
                    let nearest = value.clamp(field.min, field.max);
                    let other = if nearest == field.min { field.max } else { field.min };
                    // and a board hole of 2 mm, between the pins' sizes and the screws'
                    let between = if field.key == field::HOLE_DIAMETER.key { vec![PIN_BELOW] } else { vec![] };
                    // the radius's range is found by trying radii (the holes' rules may refuse
                    // the largest one first)
                    if field.key == field::CORNER_RADIUS.key {
                        let wrong = if value < field.min { "too small" } else { "too large" };
                        return Err(field.refuse(value, wrong, &radius_range(spec.largest_corner_radius())));
                    }
                    for end in [nearest, other].into_iter().chain(between) {
                        // refused for another field first (a radius too large for the narrowest
                        // board), that field is set to its default and the end asked again
                        let mut probe = spec.with(field, end);
                        for _ in 0..3 {
                            let Err(again) = probe.settled() else { break };
                            if again.field == field.key {
                                let wrong = if value < field.min { "too small" } else { "too large" };
                                let (_, range) = again.message.rsplit_once(": use ").expect("a refusal gives a range");
                                return Err(field.refuse(value, wrong, range.trim_end_matches('.')));
                            }
                            match FIELDS.iter().find(|g| g.key == again.field) {
                                Some(other_field) => probe = probe.with(other_field, other_field.default),
                                None => break,
                            }
                        }
                    }
                }
                return Err(refusal);
            }
        }
        spec.catalogue_rules()?;
        if crate::budget::out() {
            return Err(crate::budget::refusal());
        }
        let name = spec.screw.name();

        // An overhang the pressers stand just inside of, no further in than the board's middle.
        let longest_overhang = step_down(spec.board_length() / 2.0 - SUPPORT_WIDTH / 2.0 - 0.5);
        if hundredths(spec.overhang()) > hundredths(longest_overhang) {
            return Err(field::OVERHANG.refuse(
                spec.overhang(),
                &format!("too large for a board {} mm long (the pressers stand inside it, in the board's far half)", shown(spec.board_length())),
                &range_text(0.0, longest_overhang.max(0.0)),
            ));
        }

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
        // builds either (M3 in a floor of 0.8: built), so this is the plugin's rule. Every case
        // may have screws from below: a board without them has corner columns.
        let thinnest_floor = step_up(spec.countersink_depth());
        if hundredths(spec.floor()) < hundredths(thinnest_floor) {
            return Err(field::FLOOR.refuse(
                spec.floor(),
                &format!("too small for the countersink of an {name} screw"),
                &range_text(thinnest_floor, field::FLOOR.max),
            ));
        }

        let points = spec.hole_points();
        // The board screw passes the board's holes; holes under 2 mm take pins instead.
        if !points.is_empty() && !spec.pins() && hundredths(spec.hole_diameter()) < hundredths(spec.screw.nominal()) {
            return Err(field::HOLE_DIAMETER.refuse(
                spec.hole_diameter(),
                &format!("too small for an {name} screw"),
                &format!(
                    "{}, or {} for locating pins instead of screws, or a smaller board screw",
                    range_text(spec.screw.nominal(), field::HOLE_DIAMETER.max),
                    range_text(field::HOLE_DIAMETER.min, PIN_BELOW - 0.01)
                ),
            ));
        }

        // A radius larger than the outline allows is told first: what holds a column in a
        // corner depends on the radius, so the holes' rules would be refused for it instead.
        let radius = spec.corner_radius();
        if 2 * hundredths(radius) > hundredths(spec.outside_length().min(spec.outside_width())) {
            let (side, name) =
                if spec.outside_width() <= spec.outside_length() { (spec.outside_width(), "width") } else { (spec.outside_length(), "length") };
            return Err(field::CORNER_RADIUS.refuse(
                radius,
                &format!("too large for the {} mm outside {name}", shown(side)),
                &radius_range(spec.largest_corner_radius()),
            ));
        }

        match spec.kind {
            HoleKind::Pattern => spec.pattern_rules()?,
            HoleKind::List => spec.list_rules()?,
            HoleKind::None => {}
        }

        // The corner radius: 0 or a real round, and no more than the outline and the columns
        // leave room for.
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

    /// The rectangular pattern's holes on the board, one axis at a time: the board holds two
    /// holes at the smallest spacing, the spacing leaves both holes on it, the first hole is
    /// where both are. A hole no wall is within reach of is held from above (`Fix::FromAbove`),
    /// so reach is no rule here.
    fn pattern_rules(&self) -> Result<(), Refusal> {
        let nearest = self.nearest_hole();
        let held_by = self.held_by();
        let axes = [
            (&field::BOARD_LENGTH, &field::HOLE_SPACING_ALONG, &field::HOLE_OFFSET_ALONG, "length"),
            (&field::BOARD_WIDTH, &field::HOLE_SPACING_ACROSS, &field::HOLE_OFFSET_ACROSS, "width"),
        ];
        for (board, spacing, offset, side) in axes {
            let (b, s, o) = (self.value(board), self.value(spacing), self.value(offset));
            // the first hole's own range starts at 1 mm
            let nearest = nearest.max(offset.min);
            let smallest_board = step_up(spacing.min + 2.0 * nearest);
            if hundredths(b) < hundredths(smallest_board) {
                let two = if self.pins() { "two locating pins".to_string() } else { format!("two {} screws", self.screw.name()) };
                return Err(board.refuse(b, &format!("too small for {two} {} mm apart", shown(spacing.min)), &range_text(smallest_board, board.max)));
            }
            let widest = step_down(b - 2.0 * nearest).min(spacing.max);
            if hundredths(s) > hundredths(widest) {
                return Err(spacing.refuse(s, &format!("too large for {held_by} on the board's {} mm {side}", shown(b)), &range_text(spacing.min, widest)));
            }
            let furthest = step_down(b - s - nearest).min(offset.max);
            if hundredths(o) < hundredths(nearest) || hundredths(o) > hundredths(furthest) {
                let wrong = if hundredths(o) < hundredths(nearest) {
                    if self.pins() {
                        "too small for a locating pin and its standoff beside the wall".to_string()
                    } else {
                        format!("too small for an {} screw and its column beside the wall", self.screw.name())
                    }
                } else {
                    format!("too large for the holes {} mm further on, which would be too near the board's far edge or off it", shown(s))
                };
                return Err(offset.refuse(o, &wrong, &range_text(nearest, furthest)));
            }
        }
        Ok(())
    }

    /// The list's holes: each on the board, the nearest distance from its edges, and no two so
    /// near that their standoffs, columns or what holds them meet.
    fn list_rules(&self) -> Result<(), Refusal> {
        let nearest = self.nearest_hole();
        let held_by = self.held_by();
        for (n, &(x, y)) in self.list.points().iter().enumerate() {
            if crate::budget::out() {
                return Err(crate::budget::refusal());
            }
            for (value, board, side, along) in [(x, self.board_length(), "length", "along"), (y, self.board_width(), "width", "across")] {
                let (lo, hi) = (nearest, step_down(board - nearest));
                if hundredths(lo) > hundredths(hi) {
                    return Err(Refusal {
                        field: field::HOLE_LIST_KEY,
                        message: format!(
                            "Hole {} {along} {} mm is too large for {held_by} on the board's {} mm {side}: use a board {side} of at least {} mm.",
                            n + 1,
                            shown(value),
                            shown(board),
                            shown(step_up(2.0 * nearest))
                        ),
                    });
                }
                if hundredths(value) < hundredths(lo) || hundredths(value) > hundredths(hi) {
                    let wrong = if hundredths(value) < hundredths(lo) { "too small" } else { "too large" };
                    return Err(Refusal {
                        field: field::HOLE_LIST_KEY,
                        message: format!(
                            "Hole {} {along} {} mm is {wrong} for {held_by} on the board's {} mm {side} (the standoff and column beside the wall): use {}.",
                            n + 1,
                            shown(value),
                            shown(board),
                            range_text(lo, hi)
                        ),
                    });
                }
            }
        }
        let holes = self.holes();
        for (j, b) in holes.iter().enumerate() {
            for a in &holes[..j] {
                if self.holes_meet(a, b) {
                    let apart = step_up(self.standoff_diameter().max(self.screw_sizes().column) + APART);
                    return Err(Refusal {
                        field: field::HOLE_LIST_KEY,
                        message: format!(
                            "Hole {} at {}, {} mm is too near hole {} at {}, {} mm: their standoffs, columns or what holds the columns would meet: use holes at least {} mm apart and clear of each other's webs and blocks.",
                            b.number,
                            shown(b.x),
                            shown(b.y),
                            a.number,
                            shown(a.x),
                            shown(a.y),
                            shown(apart)
                        ),
                    });
                }
            }
        }
        Ok(())
    }

    /// What a hole takes up: in the base its standoff, in the cover its column and what holds
    /// it (both as boxes in the world).
    pub fn hole_rects(&self, hole: &Hole) -> (Rect, Vec<Rect>) {
        let (x, y) = self.hole_centre(hole);
        let base = Rect::round(x, y, self.standoff_diameter());
        let mut cover = Vec::new();
        if let Fix::Column(hold) = hole.fix {
            cover.push(Rect::round(x, y, self.screw_sizes().column));
            cover.extend(self.hold_boxes(&hole.corner, hold).into_iter().map(|b| self.world_rect(&hole.corner, b)));
        }
        (base, cover)
    }

    /// Whether two holes' standoffs, or their columns and holds, come within `APART`.
    fn holes_meet(&self, a: &Hole, b: &Hole) -> bool {
        let (base_a, cover_a) = self.hole_rects(a);
        let (base_b, cover_b) = self.hole_rects(b);
        base_a.near(&base_b, APART) || cover_a.iter().any(|r| cover_b.iter().any(|s| r.near(s, APART)))
    }
}

/// How wide a presser and its ledge are along their wall.
pub const SUPPORT_WIDTH: f64 = 3.0;

/// The part of the dialog hook's budget (`crate::budget`) the search for the clearance that
/// would do may take: about four layouts of a board on pressers.
const SEARCH_BUDGET: u64 = 1500;
/// How far a stop stands off its wall's inside (more than an opening's cut reaches past it).
pub const STOP_SHY: f64 = 0.1;
/// How far a presser and a ledge reach over and under the board when it has slid the clearance
/// away from them.
pub const SUPPORT_HOLD: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::*;

    /// Extra room no wider than a stop stands off the wall gets no stop (seed 21's campaign:
    /// 0.09 at the Back made a stop -0.01 deep).
    #[test]
    fn a_strip_too_narrow_for_a_stop_has_none() {
        for extra in [0.01, 0.09, 0.1] {
            let spec = case().with(&EXTRA_BACK, extra).settled().unwrap();
            let (laid, _) = spec.layout(&[]).unwrap();
            assert!(laid.stop_rects().iter().all(|(wall, _)| *wall != BACK), "{extra}");
        }
        let (laid, _) = case().with(&EXTRA_BACK, 0.11).settled().unwrap().layout(&[]).unwrap();
        assert!(laid.stop_rects().iter().all(|(_, r)| r.y1 > r.y0 && r.x1 > r.x0));
        assert!(laid.stop_rects().iter().any(|(wall, _)| *wall == BACK));
    }

    /// The QT Py is short enough that the posts under its two ends meet: the base's volume
    /// counts them once where they do (the ninth review's campaigns: 1.7 to 3.9 mm³ too much).
    #[test]
    fn posts_that_meet_count_once() {
        let b: &'static crate::catalogue::Board = crate::catalogue::BOARDS.iter().find(|b| b.name.contains("QT Py")).expect("the QT Py");
        let spec = CaseSpec { board: Some(b), ..case() }.board_applied().settled().unwrap();
        let (laid, _) = spec.layout(&b.openings(spec.board_thickness())).unwrap();
        let posts: Vec<Rect> = laid.press_rects().into_iter().map(|(_, _, p)| p).collect();
        assert_eq!(posts.len(), 2);
        let shared = posts[0].overlap_area(&posts[1]);
        assert!(shared > 0.3, "{shared}");
        let apart = CaseSpec { layout: Layout { press: [true, false], ..laid.layout }, ..laid }.base_volume()
            + CaseSpec { layout: Layout { press: [false, true], ..laid.layout }, ..laid }.base_volume()
            - CaseSpec { layout: Layout { press: [false, false], ..laid.layout }, ..laid }.base_volume();
        assert!((apart - laid.base_volume() - shared * laid.standoff_height()).abs() < 1e-9, "{apart} {}", laid.base_volume());
    }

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
        assert_eq!(spec.under_front_wall(), (145.5, -49.0));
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
        let seen: Vec<(f64, f64, Option<Hold>)> = spec.holes().iter().map(|h| (h.corner.along, h.corner.across, spec.hold(&h.corner))).collect();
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
            ("hole_diameter", 0.99, "Board hole diameter 0.99 mm is too small: use 1 to 6 mm."),
            ("hole_diameter", 6.01, "Board hole diameter 6.01 mm is too large: use 1 to 6 mm."),
            ("standoff_height", 0.99, "Standoff height 0.99 mm is too small: use 1 to 50 mm."),
            ("overhang", -0.01, "Overhang at the far end -0.01 mm is too small: use 0 to 30 mm."),
            ("overhang", 30.01, "Overhang at the far end 30.01 mm is too large: use 0 to 30 mm."),
            ("standoff_height", 50.01, "Standoff height 50.01 mm is too large: use 1 to 50 mm."),
            ("room_above", 4.99, "Room above the board 4.99 mm is too small: use 5 to 300 mm."),
            ("room_above", 300.01, "Room above the board 300.01 mm is too large: use 5 to 300 mm."),
            ("addon_spacing", -0.01, "Add-on spacing -0.01 mm is too small: use 0 to 100 mm."),
            ("addon_spacing", 100.01, "Add-on spacing 100.01 mm is too large: use 0 to 100 mm."),
            ("addon_height", -0.01, "Add-on height -0.01 mm is too small: use 0 to 200 mm."),
            ("addon_height", 200.01, "Add-on height 200.01 mm is too large: use 0 to 200 mm."),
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
            ("extra_front", -0.01, "Extra room at the Front -0.01 mm is too small: use 0 to 200 mm."),
            ("extra_front", 200.01, "Extra room at the Front 200.01 mm is too large: use 0 to 200 mm."),
            ("extra_back", -0.01, "Extra room at the Back -0.01 mm is too small: use 0 to 200 mm."),
            ("extra_back", 200.01, "Extra room at the Back 200.01 mm is too large: use 0 to 200 mm."),
            ("extra_left", -0.01, "Extra room at the Left -0.01 mm is too small: use 0 to 200 mm."),
            ("extra_left", 200.01, "Extra room at the Left 200.01 mm is too large: use 0 to 200 mm."),
            ("extra_right", -0.01, "Extra room at the Right -0.01 mm is too small: use 0 to 200 mm."),
            ("extra_right", 200.01, "Extra room at the Right 200.01 mm is too large: use 0 to 200 mm."),
            ("extra_above", -0.01, "Extra room above -0.01 mm is too small: use 0 to 200 mm."),
            ("extra_above", 200.01, "Extra room above 200.01 mm is too large: use 0 to 200 mm."),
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

    /// The review: clearance 8.6 to 10 passed its range but nothing could be built. Since a hole
    /// no wall can hold is held from above, any clearance in the range builds: with 9 every hole
    /// of the default is beyond reach, held from above, and the cover by corner columns.
    #[test]
    fn a_clearance_that_leaves_no_hole_within_reach_holds_the_holes_from_above() {
        let spec = case().with(&CLEARANCE, 9.0).with(&CORNER_RADIUS, 0.0).settled().unwrap();
        assert!(spec.holes().iter().all(|h| h.fix == Fix::FromAbove));
        let spec = spec.arranged(&[]).unwrap();
        assert_eq!(spec.layout.corner_columns.iter().filter(|c| **c).count(), 2);
        assert!(spec.cover_held());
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
        assert_eq!(message(case().with(&WALL, 10.006)), "Wall 10.01 mm is too large: use 1.8 to 10 mm.");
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
        // with more clearance the board's hole itself decides: 3.2 / 2
        assert_eq!(case().with(&CLEARANCE, 3.0).nearest_hole(), 1.6);
        assert_eq!(case().with(&CLEARANCE, 3.0).with(&HOLE_DIAMETER, 2.5).nearest_hole(), 1.45);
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
            "Hole spacing across the width 60 mm is too large for M2.5 screws on the board's 56 mm width: use 8 to 52 mm."
        );
        // a hole out of reach is held from above: any spacing on the board does
        assert_eq!(settled(case().with(&HOLE_SPACING_ACROSS, 8.0)), Ok(()));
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

    /// A design rule (see `REACH`): a hole more than 10 mm from every wall's inside has no
    /// column; it is screwed from above into its standoff. Built at the limit: holes 9 from the
    /// corner with clearance 1 have corner blocks; at 9.01 they are held from above.
    #[test]
    fn a_hole_beyond_reach_is_held_from_above() {
        let both = |offset: f64| case().with(&HOLE_OFFSET_ALONG, offset).with(&HOLE_OFFSET_ACROSS, offset).with(&HOLE_SPACING_ACROSS, 30.0);
        let fixes = |spec: CaseSpec| spec.settled().unwrap().holes().iter().map(|h| h.fix).collect::<Vec<_>>();
        assert_eq!(fixes(both(9.0))[0], Fix::Column(Hold::CornerBlock));
        assert_eq!(fixes(both(9.01).with(&HOLE_SPACING_ALONG, 66.98))[0], Fix::FromAbove);
        // the default's far holes along are 24.5 from the end wall: 12 from the long edges they
        // are out of reach of every wall
        assert_eq!(fixes(case().with(&HOLE_OFFSET_ACROSS, 12.0).with(&HOLE_SPACING_ACROSS, 32.0)), [Fix::Column(Hold::WebToEndWall), Fix::FromAbove, Fix::Column(Hold::WebToEndWall), Fix::FromAbove]);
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
        assert!(small().holes().iter().all(|h| h.fix == Fix::Column(Hold::CornerBlock)));
    }
}
