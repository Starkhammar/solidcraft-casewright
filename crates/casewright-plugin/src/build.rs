//! Building a case in SolidCraft. Every command shape here was first run headless on SolidCraft
//! 0.54.1 (docs/development.md, "What was verified").
//!
//! Where the case stands: its outside corner at Position X, Y, its underside at z = 0, the
//! board's length along X. Base and cover are built in place, assembled.

use crate::entries::EntryError;
use crate::host::{Host, HostError};
use crate::placement::Design;
use crate::store::StoredCase;
use case_math::case::{Column, FRONT, GROOVE_DEPTH, LEFT, LIP_HEIGHT, RIGHT};
use case_math::opening::{Part, Plan, Tool};
use case_math::{CaseSpec, Fix, Rect, Refusal};
use serde_json::{json, Value};

/// The commands the plugin runs, which is the manifest's `runtime.commands` (pinned by
/// `manifest::the_manifest_lists_the_commands_the_plugin_runs_and_no_more`).
pub const COMMANDS: [&str; 26] = [
    "storage.get",
    "storage.set",
    "component.list",
    "component.create",
    "component.activate",
    "component.activate.parent",
    "component.rename",
    "timeline.dependents",
    "timeline.delete",
    "solid.box",
    "solid.cylinder",
    "solid.fillet",
    "solid.hole",
    "plastic.lip",
    "body.print_face",
    "occurrence.move",
    "component.revert_position",
    // the manual's page
    "document.inspect",
    "sketch.create",
    "sketch.line",
    "sketch.arc.center_point",
    "sketch.circle.center",
    "sketch.text",
    "sketch.finish",
    "view.apply",
    "view.home",
];

pub fn base_name(id: &str) -> String {
    format!("{id} Base")
}

pub fn cover_name(id: &str) -> String {
    format!("{id} Cover")
}

/// What a build made, by the names SolidCraft gave it: the component (with its id), the two
/// bodies and every feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub component: String,
    pub component_id: Option<u64>,
    pub base: String,
    pub cover: String,
    pub features: Vec<String>,
    /// What the person should know about the build itself.
    pub notes: Vec<String>,
}

/// A host that notes the name of every feature made through it.
struct Noting<'a> {
    host: &'a mut dyn Host,
    features: Vec<String>,
}

impl Host for Noting<'_> {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        let asked = params.get("name").and_then(Value::as_str).map(str::to_string);
        let reply = self.host.run(command, params)?;
        if command.starts_with("solid.") || command.starts_with("plastic.") {
            // the name SolidCraft says it gave, else the one asked for
            if let Some(name) = reply.get("name").and_then(Value::as_str).map(str::to_string).or(asked) {
                self.features.push(name);
            }
        }
        Ok(reply)
    }
}

/// A length as a build command takes it: with its unit. A plain number is read in the design's
/// own unit (inches in an inch design), while picked points are always millimetres, so a build
/// with plain numbers fails in any design that is not in millimetres.
pub fn mm(value: f64) -> String {
    // rounded to take off the float noise of a sum (59.62, not 59.620000000000005)
    format!("{} mm", (value * 1e6).round() / 1e6 + 0.0)
}

fn point(x: f64, y: f64, z: f64) -> Value {
    json!([mm(x), mm(y), mm(z)])
}

/// The name SolidCraft gave the body a command made. It is the name asked for unless another
/// body of the design already has it (in any component); then SolidCraft names the new one
/// itself (`Body1`), and every later command, the reply and the stored record use that name.
fn made_body(command: &str, reply: &Value) -> Result<String, HostError> {
    reply["created_bodies"][0]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| HostError::other(format!("{command} did not say which body it made: {reply}")))
}

/// One half's shell: a block hollowed by cutting the inside out of it from the open rim to the
/// closed end, which is left `end` thick; then the inside's four upright edges rounded to the
/// inside corner radius and the outside's to the corner radius (each left sharp at 0, which
/// solid.fillet refuses). Inside first: with a large radius the inside box's corner lies outside
/// a rounded block, and its edge would not be there to pick.
///
/// solid.shell is not used: at some radius and wall pairs it made the round inside corner a
/// spline (wall 2.5 with radius 7.16, wall 4 with 8.67, ...), and plastic.lip then refused the
/// rim ("a rim edge that is a spline"). A rounded edge of a cut is a true arc at every radius.
///
/// `open` and `closed` are the heights of the open rim and of the closed end's outside.
fn tray(host: &mut dyn Host, spec: &CaseSpec, part: &str, body_name: &str, open: f64, closed: f64, end: f64) -> Result<String, HostError> {
    let place = spec.footprint();
    let wall = spec.wall();
    // which way the closed end lies from the open rim
    let out = if closed > open { 1.0 } else { -1.0 };
    let (low, high) = (open.min(closed), open.max(closed));
    let reply = host.run(
        "solid.box",
        json!({
            "corner": point(place.x0, place.y0, low), "length": mm(spec.outside_length()), "width": mm(spec.outside_width()),
            "height": mm(high - low), "name": format!("{part} Block"), "body_name": body_name
        }),
    )?;
    let body = made_body("solid.box", &reply)?;
    // the inside, from the closed end's inside to a millimetre past the open rim (a cut that
    // ends on a face leaves a film or not by a hair)
    let inner_end = closed - out * end;
    let past = open - out * 1.0;
    let (bottom, top) = (inner_end.min(past), inner_end.max(past));
    let (x0, y0, x1, y1) = (place.x0 + wall, place.y0 + wall, place.x1 - wall, place.y1 - wall);
    host.run(
        "solid.box",
        json!({
            "corner": point(x0, y0, bottom), "length": mm(x1 - x0), "width": mm(y1 - y0), "height": mm(top - bottom),
            "operation": "cut", "targets": [body], "name": format!("{part} Hollow")
        }),
    )?;
    if spec.inside_corner_radius() > 0.0 {
        let z = (open + inner_end) / 2.0;
        host.run(
            "solid.fillet",
            json!({
                "edges": [[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]],
                "radius": mm(spec.inside_corner_radius()), "body": body, "name": format!("{part} Inside Corners")
            }),
        )?;
    }
    if spec.corner_radius() > 0.0 {
        let z = (low + high) / 2.0;
        host.run(
            "solid.fillet",
            json!({
                "edges": [[place.x0, place.y0, z], [place.x1, place.y0, z], [place.x0, place.y1, z], [place.x1, place.y1, z]],
                "radius": mm(spec.corner_radius()), "body": body, "name": format!("{part} Corners")
            }),
        )?;
    }
    Ok(body)
}

/// A point on the flat rim where base and cover meet: the middle of the wall, half way along
/// the length (where the wall is straight at any corner radius).
fn rim_point(spec: &CaseSpec) -> Value {
    let place = spec.footprint();
    json!([(place.x0 + place.x1) / 2.0, place.y0 + spec.wall() / 2.0, spec.split()])
}

fn box_join(host: &mut dyn Host, body: &str, r: &Rect, z0: f64, z1: f64, name: String) -> Result<Value, HostError> {
    host.run(
        "solid.box",
        json!({
            "corner": point(r.x0, r.y0, z0), "length": mm(r.x1 - r.x0), "width": mm(r.y1 - r.y0),
            "height": mm(z1 - z0), "operation": "join", "targets": [body], "name": name
        }),
    )
}

/// The base: floor, a rim up to the board's top surface with the lip on it, a standoff under
/// each mounting hole (with a locating pin on it for holes under 2 mm), a pillar under each
/// corner column, a ledge under each presser; through floor and standoff a hole for the screw
/// from below, countersunk underneath, or a pilot hole for a screw from above.
fn base(host: &mut dyn Host, id: &str, spec: &CaseSpec) -> Result<String, HostError> {
    let part = base_name(id);
    let screw = spec.screw_sizes();
    let body = tray(host, spec, &part, &part, spec.split(), 0.0, spec.floor())?;
    host.run(
        "plastic.lip",
        json!({
            "face": rim_point(spec), "width": mm(spec.lip_width()), "height": mm(LIP_HEIGHT), "type": "lip", "side": "inside",
            "body": body, "name": format!("{part} Lip")
        }),
    )?;
    let holes = spec.holes();
    let standoff_top = spec.floor() + spec.standoff_height();
    for hole in &holes {
        let (x, y) = spec.hole_centre(hole);
        let n = hole.number;
        host.run(
            "solid.cylinder",
            json!({
                "base": point(x, y, spec.floor()), "diameter": mm(spec.standoff_diameter_of(hole)), "height": mm(spec.standoff_height()),
                "operation": "join", "targets": [body], "name": format!("{part} Standoff {n}")
            }),
        )?;
        if hole.fix == Fix::Pin {
            host.run(
                "solid.cylinder",
                json!({
                    "base": point(x, y, standoff_top), "diameter": mm(spec.pin_diameter()), "height": mm(spec.board_thickness()),
                    "operation": "join", "targets": [body], "name": format!("{part} Pin {n}")
                }),
            )?;
        }
    }
    for (k, (_, rect)) in spec.pillar_rects().iter().enumerate() {
        box_join(host, &body, rect, spec.floor(), spec.split(), format!("{part} Corner Pillar {}", k + 1))?;
    }
    for (k, (wall, u)) in spec.supports().into_iter().enumerate() {
        let rect = spec.support_rect(wall, u, spec.support_reach_at(wall));
        box_join(host, &body, &rect, spec.floor(), standoff_top, format!("{part} Ledge {}", k + 1))?;
    }
    // a post under a part the cover presses on
    for (k, (_, _, post)) in spec.press_rects().into_iter().enumerate() {
        box_join(host, &body, &post, spec.floor(), standoff_top, format!("{part} Post {}", k + 1))?;
    }
    // a stop in each strip the case grew by, so that the board slides no more than the clearance
    for (k, (_, rect)) in spec.stop_rects().into_iter().enumerate() {
        box_join(host, &body, &rect, spec.floor(), spec.split(), format!("{part} Stop {}", k + 1))?;
    }
    // the holes after everything joined, so that nothing fills a hole again
    for hole in &holes {
        let (x, y) = spec.hole_centre(hole);
        let n = hole.number;
        match hole.fix {
            Fix::Column(_) => host.run(
                "solid.hole",
                json!({
                    "position": point(x, y, 0.0), "type": "countersink", "diameter": mm(screw.clearance), "cs_diameter": mm(screw.countersink),
                    "cs_angle": "90 deg", "depth": mm(spec.floor() + spec.standoff_height()), "targets": [body], "name": format!("{part} Screw Hole {n}")
                }),
            )?,
            Fix::FromAbove => host.run(
                "solid.hole",
                json!({
                    "position": point(x, y, standoff_top), "diameter": mm(screw.pilot), "depth": mm(spec.standoff_pilot_depth()),
                    "targets": [body], "name": format!("{part} Pilot Hole {n}")
                }),
            )?,
            Fix::Pin => continue,
        };
    }
    for (k, column) in spec.columns().iter().filter(|c| c.hole.is_none()).enumerate() {
        let (x, y) = spec.column_centre(column);
        host.run(
            "solid.hole",
            json!({
                "position": point(x, y, 0.0), "type": "countersink", "diameter": mm(screw.clearance), "cs_diameter": mm(screw.countersink),
                "cs_angle": "90 deg", "depth": mm(spec.split()), "targets": [body], "name": format!("{part} Corner Screw Hole {}", k + 1)
            }),
        )?;
    }
    Ok(body)
}

/// A column's name: over hole `n`, or the `k`th in the case's corners.
fn column_name(part: &str, what: &str, column: &Column, corner_number: &mut usize) -> String {
    match column.hole {
        Some(n) => format!("{part} {what} {n}"),
        None => {
            *corner_number += 1;
            format!("{part} Corner {what} {corner_number}")
        }
    }
}

/// The cover: four walls and the top, a groove for the base's lip, a screw column over each
/// hole a wall holds and in each corner that has one, from the ceiling down to just above the
/// board, held to the walls by a corner block or a web, with a pilot hole for the screw; and the
/// pressers, each a rib from the top and its wall down to just above the board.
fn cover(host: &mut dyn Host, id: &str, spec: &CaseSpec) -> Result<String, HostError> {
    let part = cover_name(id);
    let screw = spec.screw_sizes();
    let body = tray(host, spec, &part, &part, spec.split(), spec.outside_height(), spec.top())?;
    // plastic.lip cuts a groove `height + gap` deep and `width + gap` wide
    host.run(
        "plastic.lip",
        json!({
            "face": rim_point(spec), "width": mm(spec.lip_width()), "height": mm(GROOVE_DEPTH - spec.joint_gap()), "gap": mm(spec.joint_gap()),
            "type": "groove", "side": "inside", "body": body, "name": format!("{part} Groove")
        }),
    )?;
    let columns = spec.columns();
    let mut corner_number = 0;
    for column in &columns {
        let (x, y) = spec.column_centre(column);
        host.run(
            "solid.cylinder",
            json!({
                "base": point(x, y, spec.foot_of(column)), "diameter": mm(screw.column), "height": mm(spec.length_of(column)),
                "operation": "join", "targets": [body], "name": column_name(&part, "Column", column, &mut corner_number)
            }),
        )?;
    }
    for (n, (rect, bottom)) in spec.hold_rects().into_iter().zip(spec.hold_bottoms()).enumerate() {
        box_join(host, &body, &rect, bottom, spec.ceiling(), format!("{part} Web {}", n + 1))?;
    }
    // a presser: the rib from a joint gap off the wall over the board, down to just above it,
    // and a strip that joins it to the wall above the groove (beside the lip it keeps the gap)
    let gap = spec.joint_gap();
    for (k, (wall, u)) in spec.supports().into_iter().enumerate() {
        let rect = spec.support_rect(wall, u, spec.support_reach_at(wall));
        let (rib, strip) = match wall {
            LEFT => (Rect { x0: rect.x0 + gap, ..rect }, Rect { x1: rect.x0 + gap, ..rect }),
            RIGHT => (Rect { x1: rect.x1 - gap, ..rect }, Rect { x0: rect.x1 - gap, ..rect }),
            FRONT => (Rect { y0: rect.y0 + gap, ..rect }, Rect { y1: rect.y0 + gap, ..rect }),
            _ => (Rect { y1: rect.y1 - gap, ..rect }, Rect { y0: rect.y1 - gap, ..rect }),
        };
        box_join(host, &body, &rib, spec.column_foot(), spec.ceiling(), format!("{part} Presser {}", k + 1))?;
        box_join(host, &body, &strip, spec.web_bottom(), spec.ceiling(), format!("{part} Presser {} Strip", k + 1))?;
    }
    // a pad from the top down to just above a part of the board it presses on
    for (k, (pad, foot, _)) in spec.press_rects().into_iter().enumerate() {
        box_join(host, &body, &pad, foot, spec.ceiling(), format!("{part} Pad {}", k + 1))?;
    }
    // the pilot holes last: a web joined after its column's hole fills part of the hole again
    // (seen in a build: the cover came out a quarter of a pilot hole heavier at each block)
    let mut corner_number = 0;
    for column in &columns {
        let (x, y) = spec.column_centre(column);
        host.run(
            "solid.hole",
            json!({
                "position": point(x, y, spec.foot_of(column)), "diameter": mm(screw.pilot), "depth": mm(spec.pilot_of(column)),
                "targets": [body], "name": column_name(&part, "Pilot Hole", column, &mut corner_number)
            }),
        )?;
    }
    Ok(body)
}

/// The cuts of the openings, each made of one to six solids taken out of the base or the
/// cover (`case_math::opening`).
fn openings(host: &mut dyn Host, id: &str, spec: &CaseSpec, plan: &Plan, base: &str, cover: &str) -> Result<(), HostError> {
    for cut in &plan.cuts {
        let (part, body) = match cut.part {
            Part::Base => (base_name(id), base),
            Part::Cover => (cover_name(id), cover),
        };
        let numbers: Vec<String> = cut.openings.iter().map(u32::to_string).collect();
        let what = if numbers.len() == 1 { "Opening" } else { "Openings" };
        for (n, tool) in spec.tools(cut).into_iter().enumerate() {
            let name = format!("{part} {what} {} Cut {}", numbers.join("+"), n + 1);
            match tool {
                Tool::Box { min, max } => host.run(
                    "solid.box",
                    json!({
                        "corner": point(min[0], min[1], min[2]), "length": mm(max[0] - min[0]), "width": mm(max[1] - min[1]),
                        "height": mm(max[2] - min[2]), "operation": "cut", "targets": [body], "name": name
                    }),
                )?,
                Tool::Cylinder { axis, base, diameter, length } => host.run(
                    "solid.cylinder",
                    json!({
                        "base": point(base[0], base[1], base[2]), "axis": axis.to_string(), "diameter": mm(diameter), "height": mm(length),
                        "operation": "cut", "targets": [body], "name": name
                    }),
                )?,
            };
        }
    }
    Ok(())
}

/// Base and cover with their openings in the active component, each with the face it is
/// printed on marked (the base's underside, the cover's top). Returns the bodies' names and
/// the names of the features made.
///
/// Every feature is made on its own, none by a pattern: a pattern names the features it copies,
/// SolidCraft lets two features have one name and then copies the first of them, and the plugin
/// has no way to see which feature names a design already has.
fn bodies(host: &mut dyn Host, id: &str, spec: &CaseSpec, plan: &Plan) -> Result<(String, String, Vec<String>), HostError> {
    let mut noting = Noting { host, features: Vec::new() };
    let base = base(&mut noting, id, spec)?;
    let cover = cover(&mut noting, id, spec)?;
    openings(&mut noting, id, spec, plan, &base, &cover)?;
    let Noting { host, features } = noting;
    let (mx, my) = spec.under_front_wall();
    host.run("body.print_face", json!({"body": base, "point": [mx, my, 0.0]}))?;
    // on the top above the front wall, where no opening in the top can be
    let place = spec.footprint();
    let on_top = [(place.x0 + place.x1) / 2.0, place.y0 + spec.wall() / 2.0, spec.outside_height()];
    host.run("body.print_face", json!({"body": cover, "point": on_top}))?;
    Ok((base, cover, features))
}

/// The whole case, in a new component named after its outside size: the base and the cover
/// assembled. The component is made in the design itself, whichever is active, so that the
/// case stands where its position says in the world; the component that was active (`design`,
/// the list made before) is active again afterwards.
pub fn case(host: &mut dyn Host, id: &str, spec: &CaseSpec, plan: &Plan, design: &Design) -> Result<Built, HostError> {
    let reply = host.run("component.create", json!({"name": spec.name(id), "parent": design.root()}))?;
    let component = reply["name"].as_str().map(str::to_string).unwrap_or_else(|| spec.name(id));
    let component_id = reply["component"].as_u64();
    let (base, cover, features) = bodies(host, id, spec, plan)?;
    reactivate(host, design, design.root())?;
    Ok(Built { component, component_id, base, cover, features, notes: Vec::new() })
}

/// Makes the component active again that was active before a build in a component placed in
/// `parent`.
fn reactivate(host: &mut dyn Host, design: &Design, parent: u64) -> Result<(), HostError> {
    if design.root_active() && parent == design.root() {
        host.run("component.activate.parent", json!({}))?;
    } else {
        host.run("component.activate", design.reactivate())?;
    }
    Ok(())
}

/// The stored case's component in a design's `component.list`: by its id; a case stored
/// without one by its name, when one component has it.
///
/// A case whose component no longer sits where it was made (the person moved or turned it, or
/// a component it is in) is refused: SolidCraft builds new features in a moved component in
/// another frame than its picks are read in, and the build fails half way (the review's
/// `no edge at [2, 2, 5.3]`, with picks in either frame). Casewright makes every case in the
/// design itself, at the origin's frame, so only a move by the person leads here.
/// Whether a body of this name is in the design, in whichever component.
pub fn has_body(list: &Value, name: &str) -> bool {
    list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|component| component["bodies"].as_array().into_iter().flatten())
        .any(|body| body.as_str() == Some(name) || body["name"].as_str() == Some(name))
}

/// Whether a stored case is gone from the design: neither its base nor its cover is there by
/// name, and its component is not there or holds no body (bodies the person renamed stay in
/// the component; bodies removed with solid.remove do not).
pub fn case_gone(list: &Value, stored: &StoredCase) -> bool {
    if has_body(list, &stored.base) || has_body(list, &stored.cover) {
        return false;
    }
    let component = list["components"].as_array().into_iter().flatten().find(|c| match stored.component_id {
        Some(id) => c["id"].as_u64() == Some(id),
        None => c["name"].as_str() == Some(stored.component.as_str()),
    });
    component.is_none_or(|c| c["bodies"].as_array().is_none_or(|b| b.is_empty()))
}

pub fn find_component<'a>(list: &'a Value, id: &str, stored: &StoredCase) -> Result<&'a Value, EntryError> {
    let root = Design { list }.root();
    let components: Vec<&Value> = list["components"].as_array().into_iter().flatten().filter(|c| c["id"].as_u64() != Some(root)).collect();
    let by_name: Vec<&&Value> = components.iter().filter(|c| c["name"] == stored.component.as_str()).collect();
    let found = match stored.component_id {
        Some(component) => components.iter().find(|c| c["id"].as_u64() == Some(component)).copied(),
        None if by_name.len() == 1 => Some(*by_name[0]),
        None => None,
    };
    let component = found.ok_or_else(|| {
        EntryError::Refused(Refusal {
            field: "case",
            message: format!(
                "Case {id}'s component ({}) is no longer in the design, so the case cannot be built again: make a new one with Create Case.",
                stored.component
            ),
        })
    })?;
    // a case whose base and cover the person removed is gone, its component kept or not
    if case_gone(list, stored) {
        return Err(EntryError::Refused(Refusal {
            field: "case",
            message: format!(
                "Case {id}'s base and cover ({}, {}) are no longer in the design, so the case is gone: make a new one with Create Case.",
                stored.base, stored.cover
            ),
        }));
    }
    // a move the person has not captured would be lost with the one the build makes
    let design = Design { list };
    let number = component["id"].as_u64().unwrap_or_default();
    if design.path(number).iter().any(|&occurrence| design.pending(occurrence)) {
        return Err(EntryError::Refused(Refusal {
            field: "case",
            message: format!(
                "Case {id}'s component ({}) has a move or turn that is not captured yet: capture its position (Capture Position) or revert it, then change the case.",
                component["name"].as_str().unwrap_or(&stored.component)
            ),
        }));
    }
    Ok(component)
}

/// At most this many names are put in a message.
const NAMED: usize = 6;

/// Builds a stored case again from a specification: removes every feature the earlier build
/// made (which takes its bodies with them) and builds anew in the case's own component, which
/// keeps its place, its id and, unless the case's size changed, its name.
///
/// Features a person built on the case's bodies would fail without them, so they are removed
/// too: but only when `anyway` is set. Without it the rebuild is refused, before anything is
/// changed, with a message that names them.
///
/// `list` is the design's `component.list` (full, not compact), made before. Wherever the
/// case's component has been placed, the build follows it; the component that was active is
/// active again afterwards.
#[allow(clippy::too_many_arguments)]
pub fn rebuild(
    host: &mut dyn Host,
    id: &str,
    stored: &StoredCase,
    spec: &CaseSpec,
    plan: &Plan,
    anyway: bool,
    list: &Value,
) -> Result<Built, EntryError> {
    let design = Design { list };
    let component = find_component(list, id, stored)?;
    let component_id = component["id"].clone();
    let number = component_id.as_u64().unwrap_or_default();
    let present: Vec<&str> = component["features"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // what the earlier build made and is still there (a feature deleted by hand is passed over)
    let own: Vec<String> = if stored.features.is_empty() {
        // a case stored before features were kept: its features are known by their names
        let (base, cover) = (format!("{} ", base_name(id)), format!("{} ", cover_name(id)));
        present.iter().filter(|f| f.starts_with(&base) || f.starts_with(&cover)).map(|f| f.to_string()).collect()
    } else {
        stored.features.iter().filter(|f| present.contains(&f.as_str())).cloned().collect()
    };
    // what a person built on the two bodies: everything that would fail without their blocks
    let mut theirs: Vec<String> = Vec::new();
    for block in [format!("{} Block", base_name(id)), format!("{} Block", cover_name(id))] {
        if !own.contains(&block) {
            continue;
        }
        let reply = host.run("timeline.dependents", json!({"feature": block}))?;
        for key in ["deleted_with_it", "would_fail"] {
            for name in reply[key].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if !own.iter().any(|f| f == name) && !theirs.iter().any(|f| f == name) {
                    theirs.push(name.to_string());
                }
            }
        }
    }
    if !theirs.is_empty() && !anyway {
        let mut names = theirs[..theirs.len().min(NAMED)].join(", ");
        if theirs.len() > NAMED {
            names.push_str(&format!(" and {} more", theirs.len() - NAMED));
        }
        let (these, them) = if theirs.len() == 1 { ("a feature", "it") } else { ("features", "them") };
        return Err(EntryError::Refused(Refusal {
            field: "rebuild_anyway",
            message: format!(
                "Case {id} has {these} of your own built on it ({names}): building the case again removes {them}. Tick Rebuild anyway to go on, and make {them} again afterwards."
            ),
        }));
    }
    // A case placed anywhere but at the design's origin is built with its placement put there
    // for the build, as a move not captured, and given back after it (see `placement`).
    let moved = (!design.placement(number).is_identity()).then(|| design.occurrence(number)).flatten();
    if let Some(occurrence) = moved {
        let parent = design.parent(number).map(|p| design.placement(p)).unwrap_or_default();
        let mut params = json!({
            "occurrence": occurrence["id"], "to_matrix": parent.inverse().rows(), "capture": false
        });
        if design.path(number).len() > 1 {
            params["path"] = json!(design.path(number));
        }
        if occurrence["grounded"].as_bool() == Some(true) {
            params["move_grounded"] = json!(true);
        }
        host.run("occurrence.move", params)?;
    }
    host.run("component.activate", json!({"component": component_id}))?;
    let doomed: Vec<&String> = own.iter().chain(&theirs).collect();
    if !doomed.is_empty() {
        host.run("timeline.delete", json!({"features": doomed}))?;
    }
    let (base, cover, features) = bodies(host, id, spec, plan)?;
    reactivate(host, &design, design.parent(number).unwrap_or_else(|| design.root()))?;
    if let Some(occurrence) = moved {
        host.run("component.revert_position", json!({"occurrences": [occurrence["id"]]}))?;
    }
    // the name follows the size, unless the person gave the component a name of their own
    let mut name = component["name"].as_str().unwrap_or(&stored.component).to_string();
    if name == stored.spec.name(id) && name != spec.name(id) {
        let reply = host.run("component.rename", json!({"component": component_id, "name": spec.name(id)}))?;
        name = reply["name"].as_str().map(str::to_string).unwrap_or_else(|| spec.name(id));
    }
    // bodies the person renamed get the case's names again: say so
    let bodies: Vec<&str> = component["bodies"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let theirs: Vec<&str> = bodies.iter().copied().filter(|b| *b != stored.base && *b != stored.cover).collect();
    let mut notes = Vec::new();
    if !theirs.is_empty() && (!bodies.contains(&stored.base.as_str()) || !bodies.contains(&stored.cover.as_str())) {
        notes.push(format!(
            "The case's bodies had names of your own ({}): built again, they are named {base} and {cover}; rename them again if you want yours.",
            theirs.join(", ")
        ));
    }
    Ok(Built { component: name, component_id: component_id.as_u64(), base, cover, features, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;
    use case_math::field::*;
    use case_math::Screw;

    fn built(spec: CaseSpec) -> FakeHost {
        let mut host = FakeHost::default();
        let list = json!({"active": 0, "components": [{"id": 0, "parent": null}]});
        let made = case(&mut host, "c1", &spec, &Plan::default(), &Design { list: &list }).unwrap();
        assert_eq!(
            (made.component.as_str(), made.component_id, made.base.as_str(), made.cover.as_str()),
            (spec.name("c1").as_str(), Some(1), "c1 Base", "c1 Cover")
        );
        assert_eq!(made.features, host.features);
        host
    }

    #[test]
    fn the_default_case_in_order() {
        let host = built(CaseSpec::default());
        let names: Vec<&str> = host.features.iter().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "c1 Base Block",
                "c1 Base Hollow",
                "c1 Base Inside Corners",
                "c1 Base Corners",
                "c1 Base Lip",
                "c1 Base Standoff 1",
                "c1 Base Standoff 2",
                "c1 Base Standoff 3",
                "c1 Base Standoff 4",
                "c1 Base Screw Hole 1",
                "c1 Base Screw Hole 2",
                "c1 Base Screw Hole 3",
                "c1 Base Screw Hole 4",
                "c1 Cover Block",
                "c1 Cover Hollow",
                "c1 Cover Inside Corners",
                "c1 Cover Corners",
                "c1 Cover Groove",
                "c1 Cover Column 1",
                "c1 Cover Column 2",
                "c1 Cover Column 3",
                "c1 Cover Column 4",
                "c1 Cover Web 1",
                "c1 Cover Web 2",
                "c1 Cover Web 3",
                "c1 Cover Web 4",
                "c1 Cover Web 5",
                "c1 Cover Web 6",
                "c1 Cover Pilot Hole 1",
                "c1 Cover Pilot Hole 2",
                "c1 Cover Pilot Hole 3",
                "c1 Cover Pilot Hole 4",
            ]
        );
        assert_eq!(host.commands()[0], "component.create");
        assert_eq!(host.calls[0].1, json!({"name": "c1 Case 91 x 62 x 26.6", "parent": 0}));
        assert_eq!(&host.commands()[33..], ["body.print_face", "body.print_face", "component.activate.parent"]);
        assert_eq!(host.depth, 0, "the component that was active is active again");
        assert_eq!(host.components, ["c1 Case 91 x 62 x 26.6"]);
        assert_eq!(host.bodies, ["c1 Base", "c1 Cover"]);
    }

    #[test]
    fn the_base_is_a_tray_up_to_the_board_s_top_with_a_lip() {
        let host = built(CaseSpec::default());
        assert_eq!(
            host.feature("c1 Base Block"),
            &json!({"corner": ["0 mm", "0 mm", "0 mm"], "length": "91 mm", "width": "62 mm", "height": "8.6 mm", "name": "c1 Base Block", "body_name": "c1 Base"})
        );
        assert_eq!(
            host.feature("c1 Base Corners"),
            &json!({"edges": [[0.0, 0.0, 4.3], [91.0, 0.0, 4.3], [0.0, 62.0, 4.3], [91.0, 62.0, 4.3]], "radius": "3 mm", "body": "c1 Base", "name": "c1 Base Corners"})
        );
        // hollowed from the floor's top to a millimetre above the rim, its corners rounded to
        // the corner radius less the wall
        assert_eq!(
            host.feature("c1 Base Hollow"),
            &json!({
                "corner": ["2 mm", "2 mm", "2 mm"], "length": "87 mm", "width": "58 mm", "height": "7.6 mm",
                "operation": "cut", "targets": ["c1 Base"], "name": "c1 Base Hollow"
            })
        );
        assert_eq!(
            host.feature("c1 Base Inside Corners"),
            &json!({"edges": [[2.0, 2.0, 5.3], [89.0, 2.0, 5.3], [2.0, 60.0, 5.3], [89.0, 60.0, 5.3]], "radius": "1 mm", "body": "c1 Base", "name": "c1 Base Inside Corners"})
        );
        assert_eq!(
            host.feature("c1 Base Lip"),
            &json!({"face": [45.5, 1.0, 8.6], "width": "0.9 mm", "height": "1.5 mm", "type": "lip", "side": "inside", "body": "c1 Base", "name": "c1 Base Lip"})
        );
    }

    #[test]
    fn a_standoff_and_a_countersunk_hole_under_each_mounting_hole() {
        let host = built(CaseSpec::default());
        assert_eq!(
            host.feature("c1 Base Standoff 1"),
            &json!({"base": ["6.5 mm", "6.5 mm", "2 mm"], "diameter": "6 mm", "height": "5 mm", "operation": "join", "targets": ["c1 Base"], "name": "c1 Base Standoff 1"})
        );
        assert_eq!(host.feature("c1 Base Standoff 2")["base"], json!(["64.5 mm", "6.5 mm", "2 mm"]));
        assert_eq!(host.feature("c1 Base Standoff 3")["base"], json!(["6.5 mm", "55.5 mm", "2 mm"]));
        assert_eq!(host.feature("c1 Base Standoff 4")["base"], json!(["64.5 mm", "55.5 mm", "2 mm"]));
        assert_eq!(
            host.feature("c1 Base Screw Hole 4"),
            &json!({
                "position": ["64.5 mm", "55.5 mm", "0 mm"], "type": "countersink", "diameter": "2.9 mm", "cs_diameter": "5.7 mm", "cs_angle": "90 deg",
                "depth": "7 mm", "targets": ["c1 Base"], "name": "c1 Base Screw Hole 4"
            })
        );
    }

    #[test]
    fn the_cover_is_walls_and_top_with_a_groove() {
        let host = built(CaseSpec::default());
        // from the split at 8.6 to the top at 26.6
        let block = host.feature("c1 Cover Block");
        assert_eq!(
            (&block["corner"], &block["height"], &block["body_name"]),
            (&json!(["0 mm", "0 mm", "8.6 mm"]), &json!("18 mm"), &json!("c1 Cover"))
        );
        // hollowed from a millimetre below the rim to the ceiling
        let hollow = host.feature("c1 Cover Hollow");
        assert_eq!((&hollow["corner"], &hollow["height"]), (&json!(["2 mm", "2 mm", "7.6 mm"]), &json!("17 mm")));
        assert_eq!(host.feature("c1 Cover Inside Corners")["edges"][0], json!([2.0, 2.0, 16.6]));
        // the groove is asked 1.6 deep with a gap of 0.2: SolidCraft cuts it 1.8 deep
        assert_eq!(
            host.feature("c1 Cover Groove"),
            &json!({"face": [45.5, 1.0, 8.6], "width": "0.9 mm", "height": "1.6 mm", "gap": "0.2 mm", "type": "groove", "side": "inside", "body": "c1 Cover", "name": "c1 Cover Groove"})
        );
    }

    #[test]
    fn a_column_over_each_hole_held_from_above_the_groove() {
        let host = built(CaseSpec::default());
        assert_eq!(
            host.feature("c1 Cover Column 2"),
            &json!({"base": ["64.5 mm", "6.5 mm", "8.8 mm"], "diameter": "5.5 mm", "height": "15.8 mm", "operation": "join", "targets": ["c1 Cover"], "name": "c1 Cover Column 2"})
        );
        // a corner block's first box, and a web: from 10.4 (above the groove) to the ceiling at 24.6
        assert_eq!(
            host.feature("c1 Cover Web 1"),
            &json!({"corner": ["2 mm", "2.25 mm", "10.4 mm"], "length": "4.5 mm", "width": "4.25 mm", "height": "14.2 mm", "operation": "join", "targets": ["c1 Cover"], "name": "c1 Cover Web 1"})
        );
        assert_eq!(host.feature("c1 Cover Web 3")["corner"], json!(["61.75 mm", "2 mm", "10.4 mm"]));
        assert_eq!(
            host.feature("c1 Cover Pilot Hole 1"),
            &json!({"position": ["6.5 mm", "6.5 mm", "8.8 mm"], "diameter": "2.1 mm", "depth": "10 mm", "targets": ["c1 Cover"], "name": "c1 Cover Pilot Hole 1"})
        );
    }

    /// A web joined after a pilot hole fills part of it again.
    #[test]
    fn every_hole_is_made_after_what_could_fill_it() {
        let host = built(CaseSpec::default());
        let place = |name: &str| host.features.iter().position(|f| f == name).unwrap();
        assert!(place("c1 Cover Web 6") < place("c1 Cover Pilot Hole 1"));
        assert!(place("c1 Base Standoff 4") < place("c1 Base Screw Hole 1"));
    }

    #[test]
    fn each_body_s_print_face_is_marked() {
        let host = built(CaseSpec::default());
        assert_eq!(
            host.all("body.print_face"),
            [&json!({"body": "c1 Base", "point": [45.5, 1.0, 0.0]}), &json!({"body": "c1 Cover", "point": [45.5, 1.0, 26.6]})]
        );
        assert_eq!(host.print_faces, ["c1 Base", "c1 Cover"]);
    }

    #[test]
    fn radius_0_leaves_the_fillets_out() {
        let host = built(CaseSpec::default().with(&CORNER_RADIUS, 0.0));
        assert!(host.all("solid.fillet").is_empty());
        // square inside corners: one box a corner block, so four webs in all
        assert_eq!(host.features.iter().filter(|f| f.contains(" Web ")).count(), 4);
    }

    #[test]
    fn a_radius_at_the_wall_leaves_the_inside_corners_sharp() {
        let host = built(CaseSpec::default().with(&CORNER_RADIUS, 2.0));
        assert_eq!(host.all("solid.fillet").len(), 2);
        assert!(!host.features.iter().any(|f| f.ends_with("Inside Corners")));
    }

    #[test]
    fn the_inside_corner_radius_is_the_radius_less_the_wall() {
        let host = built(CaseSpec::default().with(&WALL, 2.5).with(&CLEARANCE, 3.0).with(&CORNER_RADIUS, 7.16));
        assert_eq!(host.feature("c1 Base Inside Corners")["radius"], "4.66 mm");
        assert_eq!(host.feature("c1 Cover Inside Corners")["radius"], "4.66 mm");
    }

    #[test]
    fn the_floor_is_as_thick_as_asked() {
        let host = built(CaseSpec::default().with(&FLOOR, 3.0));
        let block = host.feature("c1 Base Block");
        assert_eq!((&block["corner"], &block["height"]), (&json!(["0 mm", "0 mm", "0 mm"]), &json!("9.6 mm")));
        let hollow = host.feature("c1 Base Hollow");
        assert_eq!((&hollow["corner"][2], &hollow["height"]), (&json!("3 mm"), &json!("7.6 mm")));
        assert_eq!(host.feature("c1 Base Standoff 1")["base"][2], "3 mm");
        let host = built(CaseSpec::default().with(&WALL, 4.0).with(&FLOOR, 1.5));
        assert_eq!(host.feature("c1 Base Hollow")["corner"], json!(["4 mm", "4 mm", "1.5 mm"]));
    }

    #[test]
    fn the_top_is_as_thick_as_asked() {
        let host = built(CaseSpec::default().with(&TOP, 1.0));
        let block = host.feature("c1 Cover Block");
        assert_eq!((&block["corner"][2], &block["height"]), (&json!("8.6 mm"), &json!("17 mm")));
        // from 7.6 to the ceiling at 24.6
        assert_eq!(host.feature("c1 Cover Hollow")["height"], "17 mm");
        assert_eq!(host.all("body.print_face")[1]["point"], json!([45.5, 1.0, 25.6]));
    }

    #[test]
    fn the_case_is_built_where_it_stands() {
        let host = built(CaseSpec::default().with(&POS_X, 101.0).with(&POS_Y, -20.0));
        assert_eq!(host.feature("c1 Base Block")["corner"], json!(["101 mm", "-20 mm", "0 mm"]));
        assert_eq!(host.feature("c1 Base Corners")["edges"][3], json!([192.0, 42.0, 4.3]));
        assert_eq!(host.feature("c1 Cover Column 1")["base"], json!(["107.5 mm", "-13.5 mm", "8.8 mm"]));
        assert_eq!(host.feature("c1 Base Lip")["face"], json!([146.5, -19.0, 8.6]));
    }

    #[test]
    fn the_screw_sets_the_holes() {
        let host = built(CaseSpec { screw: Screw::M3, ..CaseSpec::default() });
        let hole = host.feature("c1 Base Screw Hole 1");
        assert_eq!((&hole["diameter"], &hole["cs_diameter"]), (&json!("3.4 mm"), &json!("6.92 mm")));
        assert_eq!(host.feature("c1 Cover Pilot Hole 1")["diameter"], "2.5 mm");
        assert_eq!(host.feature("c1 Base Standoff 1")["diameter"], "6.5 mm");
        assert_eq!(host.feature("c1 Cover Column 1")["diameter"], "5.9 mm");
    }

    #[test]
    fn lengths_carry_their_unit_and_no_float_noise() {
        assert_eq!(mm(59.620000000000005), "59.62 mm");
        assert_eq!(mm(-0.8), "-0.8 mm");
        assert_eq!(mm(-0.0), "0 mm");
        // every length of every command is a text with its unit; only picks are plain numbers
        let host = built(CaseSpec::default().with(&WALL, 2.31).with(&FLOOR, 3.0).with(&TOP, 1.0));
        for (command, params) in &host.calls {
            for (key, value) in params.as_object().unwrap() {
                let lengths: Vec<&Value> = match key.as_str() {
                    "corner" | "base" | "position" => value.as_array().unwrap().iter().collect(),
                    "length" | "width" | "height" | "radius" | "thickness" | "distance" | "diameter" | "cs_diameter" | "depth" | "gap" => {
                        vec![value]
                    }
                    "edges" | "faces" | "face" | "point" => {
                        assert!(value.to_string().chars().all(|c| !c.is_alphabetic()), "{command} {key}: a pick is plain numbers");
                        continue;
                    }
                    _ => continue,
                };
                for length in lengths {
                    assert!(length.as_str().is_some_and(|text| text.ends_with(" mm")), "{command} {key}: {length}");
                }
            }
        }
    }

    /// Other bodies already have the names: SolidCraft names the new ones itself, and the later
    /// commands work on those.
    #[test]
    fn names_already_taken_are_followed() {
        let mut host = FakeHost { bodies: vec!["c1 Base".into(), "c1 Cover".into()], ..FakeHost::default() };
        let list = json!({"active": 0, "components": [{"id": 0, "parent": null}]});
        let made = case(&mut host, "c1", &CaseSpec::default().with(&FLOOR, 3.0), &Plan::default(), &Design { list: &list }).unwrap();
        assert_eq!((made.base.as_str(), made.cover.as_str()), ("Body1", "Body2"));
        assert_eq!(host.feature("c1 Base Lip")["body"], "Body1");
        assert_eq!(host.feature("c1 Base Hollow")["targets"], json!(["Body1"]));
        assert_eq!(host.feature("c1 Base Screw Hole 3")["targets"], json!(["Body1"]));
        assert_eq!(host.feature("c1 Cover Groove")["body"], "Body2");
        assert_eq!(host.feature("c1 Cover Web 2")["targets"], json!(["Body2"]));
        assert_eq!(host.all("body.print_face")[1]["body"], "Body2");
    }
}
