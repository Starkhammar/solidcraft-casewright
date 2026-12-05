//! The manual's pictures, drawn from the plugin's own geometry: a case is made as Create Case
//! would make it (`read_case`, `settled`, `layout`), then drawn seen from above (the plan: walls,
//! board, standoffs, columns, stops, ledges, pressers, openings and vents where the build puts
//! them) or cut across through a mounting hole (the section: floor, standoff, board, column, top
//! and the screw from below).

use case_math::case::{BACK, FRONT, LEFT, RIGHT};
use case_math::{CaseSpec, Opening, Rect, Wall};
use serde_json::Value;

use super::page::{Align, Item, P, LABEL_HEIGHT};
use crate::params::read_case;

const LABEL_GAP: f64 = 2.0;
const ARROW_LENGTH: f64 = 3.0;
const ARROW_ANGLE_DEG: f64 = 25.0;

pub fn label(text: &str, at: P, align: Align) -> Item {
    Item::Text { text: text.to_string(), at, height: LABEL_HEIGHT, align }
}

fn line(points: Vec<P>) -> Item {
    Item::Line { points, construction: false }
}

fn closed(mut points: Vec<P>) -> Item {
    points.push(points[0]);
    line(points)
}

/// An arrowhead at `tip`, pointing from `from`.
fn arrowhead(from: P, tip: P) -> Item {
    let len = (tip[0] - from[0]).hypot(tip[1] - from[1]);
    let u = [(tip[0] - from[0]) / len, (tip[1] - from[1]) / len];
    let turn = |deg: f64| {
        let (s, c) = deg.to_radians().sin_cos();
        [tip[0] - ARROW_LENGTH * (u[0] * c - u[1] * s), tip[1] - ARROW_LENGTH * (u[0] * s + u[1] * c)]
    };
    line(vec![turn(ARROW_ANGLE_DEG), tip, turn(-ARROW_ANGLE_DEG)])
}

/// A label with a leader line to the spot it names: the text at `at`, the line from its edge.
pub fn callout(text: &str, at: P, spot: P) -> Vec<Item> {
    let align = if spot[0] < at[0] { Align::Left } else { Align::Right };
    let start = [at[0] + if spot[0] < at[0] { -LABEL_GAP } else { LABEL_GAP }, at[1] - LABEL_HEIGHT / 2.0];
    vec![label(text, at, align), line(vec![start, spot]), arrowhead(start, spot)]
}

/// A case as Create Case makes it from `params` (with `openings` added as Add Opening would).
/// Panics on a case the plugin refuses: the topics give only cases it makes (a test draws each).
pub fn case(params: &Value, openings: &[Opening]) -> (CaseSpec, Vec<Opening>) {
    let spec = read_case(params).and_then(|s| s.settled()).unwrap_or_else(|r| panic!("{}", r.message));
    let mut all: Vec<Opening> = spec.board.map(|b| b.openings(spec.board_thickness())).unwrap_or_default();
    for (k, o) in all.iter_mut().enumerate() {
        o.number = k as u32 + 1;
    }
    let first = all.len() as u32 + 1;
    all.extend(openings.iter().enumerate().map(|(k, o)| Opening { number: first + k as u32, ..*o }));
    let (laid, _) = spec.layout(&all).unwrap_or_else(|r| panic!("{}", r.message));
    (laid, all)
}

/// Where a plan of `spec` goes on the page: its outside fitted into `room` (keeping its shape).
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    origin: P,
    x0: f64,
    y0: f64,
    pub scale: f64,
}

impl Plan {
    pub fn fit(spec: &CaseSpec, room: [P; 2]) -> Plan {
        let f = spec.footprint();
        let scale = ((room[1][0] - room[0][0]) / (f.x1 - f.x0)).min((room[1][1] - room[0][1]) / (f.y1 - f.y0));
        let w = (f.x1 - f.x0) * scale;
        let h = (f.y1 - f.y0) * scale;
        let origin = [(room[0][0] + room[1][0] - w) / 2.0, (room[0][1] + room[1][1] - h) / 2.0];
        Plan { origin, x0: f.x0, y0: f.y0, scale }
    }

    /// A point of the case's ground plan on the page.
    pub fn at(&self, x: f64, y: f64) -> P {
        [self.origin[0] + (x - self.x0) * self.scale, self.origin[1] + (y - self.y0) * self.scale]
    }

    fn rect(&self, r: &Rect) -> Item {
        closed(vec![self.at(r.x0, r.y0), self.at(r.x1, r.y0), self.at(r.x1, r.y1), self.at(r.x0, r.y1)])
    }

    /// A rectangle with its corners rounded by `radius` (case mm): four lines and four arcs.
    fn rounded(&self, r: &Rect, radius: f64) -> Vec<Item> {
        if radius <= 0.01 {
            return vec![self.rect(r)];
        }
        let k = radius;
        let mut items = vec![
            line(vec![self.at(r.x0 + k, r.y0), self.at(r.x1 - k, r.y0)]),
            line(vec![self.at(r.x1, r.y0 + k), self.at(r.x1, r.y1 - k)]),
            line(vec![self.at(r.x1 - k, r.y1), self.at(r.x0 + k, r.y1)]),
            line(vec![self.at(r.x0, r.y1 - k), self.at(r.x0, r.y0 + k)]),
        ];
        for (cx, cy, from) in [(r.x0 + k, r.y0 + k, 180.0), (r.x1 - k, r.y0 + k, 270.0), (r.x1 - k, r.y1 - k, 0.0), (r.x0 + k, r.y1 - k, 90.0)] {
            items.push(Item::Arc { centre: self.at(cx, cy), radius: k * self.scale, from_deg: from, to_deg: from + 90.0, construction: false });
        }
        items
    }

    fn circle(&self, (x, y): (f64, f64), diameter: f64) -> Item {
        Item::Circle { centre: self.at(x, y), radius: diameter / 2.0 * self.scale, construction: false }
    }
}

/// An opening's box in plan: across its wall for a wall, where it is for the Top.
fn opening_rect(spec: &CaseSpec, o: &Opening) -> Rect {
    let f = spec.footprint();
    let (bx, by) = spec.board_corner();
    let [u0, u1, v0, v1] = o.extent();
    let w = spec.wall();
    match o.wall {
        Wall::Front => Rect { x0: bx + u0, x1: bx + u1, y0: f.y0, y1: f.y0 + w },
        Wall::Back => Rect { x0: bx + u0, x1: bx + u1, y0: f.y1 - w, y1: f.y1 },
        Wall::Left => Rect { x0: f.x0, x1: f.x0 + w, y0: by + u0, y1: by + u1 },
        Wall::Right => Rect { x0: f.x1 - w, x1: f.x1, y0: by + u0, y1: by + u1 },
        Wall::Top => Rect { x0: bx + u0, x1: bx + u1, y0: by + v0, y1: by + v1 },
    }
}

/// The case seen from above, as built: outside and inside walls, the board (dashed: under the
/// cover), its holes and standoffs, the corner columns and their blocks, stops, ledges, pressers'
/// pads, the openings and the vents.
pub fn plan(spec: &CaseSpec, openings: &[Opening], plan: &Plan) -> Vec<Item> {
    let f = spec.footprint();
    let outside = Rect { x0: f.x0, x1: f.x1, y0: f.y0, y1: f.y1 };
    let mut items = plan.rounded(&outside, spec.corner_radius());
    items.extend(plan.rounded(&spec.inside(), spec.inside_corner_radius()));
    if !spec.no_board {
        let (bx, by) = spec.board_corner();
        let board = Rect { x0: bx, x1: bx + spec.board_length(), y0: by, y1: by + spec.board_width() };
        if let Item::Line { points, .. } = plan.rect(&board) {
            items.push(Item::Line { points, construction: true });
        }
    }
    for hole in spec.holes() {
        let at = spec.hole_centre(&hole);
        items.push(plan.circle(at, spec.standoff_diameter_of(&hole)));
        items.push(plan.circle(at, spec.hole_diameter()));
    }
    for (_, r) in spec.pillar_rects() {
        items.push(plan.rect(&r));
    }
    for (_, r) in spec.stop_rects() {
        items.push(plan.rect(&r));
    }
    for (wall, u) in spec.supports() {
        items.push(plan.rect(&spec.support_rect(wall, u, spec.support_reach_at(wall))));
    }
    for (pad, _, _) in spec.press_rects() {
        items.push(plan.rect(&pad));
    }
    for o in openings.iter().filter(|o| o.number < case_math::opening::VENT_FROM) {
        items.push(plan.rect(&opening_rect(spec, o)));
    }
    if let Some(wall) = spec.vents {
        for slot in spec.vent_slots(wall, openings, case_math::opening::MOST_SLOTS) {
            items.push(plan.rect(&opening_rect(spec, &slot)));
        }
    }
    items
}

/// The page point of the middle of a wall's outside, for a callout.
pub fn wall_spot(spec: &CaseSpec, plan: &Plan, wall: usize) -> P {
    let f = spec.footprint();
    let (mx, my) = ((f.x0 + f.x1) / 2.0, (f.y0 + f.y1) / 2.0);
    match wall {
        FRONT => plan.at(mx, f.y0),
        BACK => plan.at(mx, f.y1),
        LEFT => plan.at(f.x0, my),
        RIGHT => plan.at(f.x1, my),
        _ => plan.at(mx, my),
    }
}

/// Where a section across the case goes on the page: z up, the case's y to the right.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    origin: P,
    y0: f64,
    pub scale: f64,
}

impl Section {
    pub fn fit(spec: &CaseSpec, room: [P; 2]) -> Section {
        let f = spec.footprint();
        let (w, h) = (f.y1 - f.y0, spec.outside_height());
        let scale = ((room[1][0] - room[0][0]) / w).min((room[1][1] - room[0][1]) / h);
        let origin = [(room[0][0] + room[1][0] - w * scale) / 2.0, (room[0][1] + room[1][1] - h * scale) / 2.0];
        Section { origin, y0: f.y0, scale }
    }

    pub fn at(&self, y: f64, z: f64) -> P {
        [self.origin[0] + (y - self.y0) * self.scale, self.origin[1] + z * self.scale]
    }

    fn rect(&self, y0: f64, y1: f64, z0: f64, z1: f64) -> Item {
        closed(vec![self.at(y0, z0), self.at(y1, z0), self.at(y1, z1), self.at(y0, z1)])
    }
}

/// What the section shows, for callouts: page points on each part.
pub struct SectionSpots {
    pub base: P,
    pub cover: P,
    pub board: P,
    pub standoff: P,
    pub column: Option<P>,
    pub screw: Option<P>,
    pub addon: Option<P>,
}

/// The case cut across (along its width) through its first mounting hole: base (floor and
/// walls up to the board's top), cover (walls and top, from there), the standoff, the board, a
/// stacked add-on's board, the column over the hole and the screw from below (dashed).
pub fn section(spec: &CaseSpec, s: &Section) -> (Vec<Item>, SectionSpots) {
    let f = spec.footprint();
    let (y0, y1, w) = (f.y0, f.y1, spec.wall());
    let (floor, split, ceiling, height) = (spec.floor(), spec.split(), spec.ceiling(), spec.outside_height());
    let base = closed(vec![
        s.at(y0, 0.0),
        s.at(y1, 0.0),
        s.at(y1, split),
        s.at(y1 - w, split),
        s.at(y1 - w, floor),
        s.at(y0 + w, floor),
        s.at(y0 + w, split),
        s.at(y0, split),
    ]);
    let cover = closed(vec![
        s.at(y0, split),
        s.at(y0, height),
        s.at(y1, height),
        s.at(y1, split),
        s.at(y1 - w, split),
        s.at(y1 - w, ceiling),
        s.at(y0 + w, ceiling),
        s.at(y0 + w, split),
    ]);
    let mut items = vec![base, cover];
    let (_, by) = spec.board_corner();
    let under = floor + spec.standoff_height();
    let mut spots = SectionSpots {
        base: s.at(y0 + w / 2.0, floor / 2.0),
        cover: s.at(y0 + w / 2.0, (split + height) / 2.0),
        board: s.at(by + spec.board_width() * 0.7, split - spec.board_thickness() / 2.0),
        standoff: s.at(by + spec.board_width() / 2.0, (floor + under) / 2.0),
        column: None,
        screw: None,
        addon: None,
    };
    if !spec.no_board {
        items.push(s.rect(by, by + spec.board_width(), under, split));
    }
    if spec.stack() > 0.0 {
        let top = split + spec.stack();
        let thick = spec.stack() - spec.addon_spacing();
        items.push(s.rect(by, by + spec.board_width(), top - thick, top));
        spots.addon = Some(s.at(by + spec.board_width() * 0.7, top - thick / 2.0));
    }
    if let Some(hole) = spec.holes().first() {
        let (_, hy) = spec.hole_centre(hole);
        let d = spec.standoff_diameter_of(hole);
        items.push(s.rect(hy - d / 2.0, hy + d / 2.0, floor, under));
        spots.standoff = s.at(hy, (floor + under) / 2.0);
        if let Some(column) = spec.columns().into_iter().find(|c| c.hole.is_some()) {
            let (_, cy) = spec.column_centre(&column);
            let foot = spec.foot_of(&column);
            let d = spec.standoff_diameter_of(hole);
            items.push(s.rect(cy - d / 2.0, cy + d / 2.0, foot, ceiling));
            if spec.stack() > 0.0 {
                // the spacer between the boards
                items.push(s.rect(cy - d / 3.0, cy + d / 3.0, split, split + spec.addon_spacing()));
            }
            spots.column = Some(s.at(cy, (foot + ceiling) / 2.0));
            let tip = foot + spec.pilot_of(&column) - case_math::screws::PILOT_SPARE;
            items.push(Item::Line { points: vec![s.at(cy, 0.0), s.at(cy, tip)], construction: true });
            spots.screw = Some(s.at(cy, floor / 2.0));
        }
    }
    (items, spots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_plan_fits_its_room_and_draws_the_default_case() {
        let (spec, openings) = case(&json!({}), &[]);
        let room = [[-150.0, -40.0], [60.0, 80.0]];
        let p = Plan::fit(&spec, room);
        let f = spec.footprint();
        let (a, b) = (p.at(f.x0, f.y0), p.at(f.x1, f.y1));
        assert!(a[0] >= room[0][0] - 1e-9 && b[0] <= room[1][0] + 1e-9 && a[1] >= room[0][1] - 1e-9 && b[1] <= room[1][1] + 1e-9);
        let items = plan(&spec, &openings, &p);
        // outside and inside rounded (8 each), the board, four standoffs and holes
        let circles = items.iter().filter(|i| matches!(i, Item::Circle { .. })).count();
        assert_eq!(circles, 8);
        assert!(items.len() >= 25, "{}", items.len());
    }
}
