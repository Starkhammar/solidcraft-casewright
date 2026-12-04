//! Building a case in SolidCraft. Every command shape here was first run headless on SolidCraft
//! 0.54.1 (docs/development.md, "What was verified").
//!
//! Where the case stands: its outside corner at Position X, Y, its underside at z = 0, the
//! board's length along X. Base and cover are built in place, assembled.

use crate::entries::EntryError;
use crate::host::{Host, HostError};
use crate::store::StoredCase;
use case_math::case::{GROOVE_DEPTH, LIP_HEIGHT};
use case_math::opening::{Part, Plan, Tool};
use case_math::{CaseSpec, Refusal};
use serde_json::{json, Value};

/// The commands the plugin runs, which is the manifest's `runtime.commands` (pinned by
/// `manifest::the_manifest_lists_the_commands_the_plugin_runs_and_no_more`).
pub const COMMANDS: [&str; 17] = [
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
    "solid.shell",
    "solid.offset_face",
    "solid.hole",
    "plastic.lip",
    "body.print_face",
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

/// One half's shell: a block with its four upright edges rounded (left out at radius 0, which
/// solid.fillet refuses), hollowed from the face at `open`, its closed end `end` thick.
///
/// solid.shell takes one thickness, so the closed end comes out as thick as the wall. For
/// another thickness the block is made a wall thick there, and after the shell its outside face
/// is moved with solid.offset_face (outwards for a thicker end, inwards for a thinner one). The
/// outside is moved, not the inside, because the shell then never meets a block lower than its
/// own wall, which solid.shell refuses ("the wall is too thick").
///
/// `open` and `closed` are the heights of the open rim and of the finished closed end's outside.
fn tray(host: &mut dyn Host, spec: &CaseSpec, part: &str, body_name: &str, open: f64, closed: f64, end: f64) -> Result<String, HostError> {
    let place = spec.footprint();
    let wall = spec.wall();
    let (mx, my) = spec.pattern_middle();
    // which way the closed end lies from the open rim
    let out = if closed > open { 1.0 } else { -1.0 };
    let own_end = (end - wall).abs() > 1e-9;
    // the block's closed end before it is moved: a wall beyond the inside
    let block_end = closed - out * (end - wall);
    let (low, high) = (open.min(block_end), open.max(block_end));
    let reply = host.run(
        "solid.box",
        json!({
            "corner": point(place.x0, place.y0, low), "length": mm(spec.outside_length()), "width": mm(spec.outside_width()),
            "height": mm(high - low), "name": format!("{part} Block"), "body_name": body_name
        }),
    )?;
    let body = made_body("solid.box", &reply)?;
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
    host.run("solid.shell", json!({"faces": [[mx, my, open]], "thickness": mm(wall), "body": body, "name": format!("{part} Shell")}))?;
    if own_end {
        let name = if out > 0.0 { "Top" } else { "Floor" };
        host.run(
            "solid.offset_face",
            json!({"faces": [[mx, my, block_end]], "distance": mm(end - wall), "body": body, "name": format!("{part} {name}")}),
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

/// The four mounting holes in the world, in the order of `CaseSpec::corners`.
fn holes(spec: &CaseSpec) -> [(f64, f64); 4] {
    let (x, y) = spec.first_hole();
    let (dx, dy) = (spec.hole_spacing_along(), spec.hole_spacing_across());
    [(x, y), (x + dx, y), (x, y + dy), (x + dx, y + dy)]
}

/// The base: floor, a rim up to the board's top surface with the lip on it, a standoff under
/// each mounting hole, and through floor and standoff a hole for the screw, countersunk
/// underneath.
fn base(host: &mut dyn Host, id: &str, spec: &CaseSpec) -> Result<String, HostError> {
    let part = base_name(id);
    let screw = spec.screw.sizes();
    let body = tray(host, spec, &part, &part, spec.split(), 0.0, spec.floor())?;
    host.run(
        "plastic.lip",
        json!({
            "face": rim_point(spec), "width": mm(spec.lip_width()), "height": mm(LIP_HEIGHT), "type": "lip", "side": "inside",
            "body": body, "name": format!("{part} Lip")
        }),
    )?;
    for (n, (x, y)) in holes(spec).into_iter().enumerate() {
        let n = n + 1;
        host.run(
            "solid.cylinder",
            json!({
                "base": point(x, y, spec.floor()), "diameter": mm(screw.standoff), "height": mm(spec.standoff_height()),
                "operation": "join", "targets": [body], "name": format!("{part} Standoff {n}")
            }),
        )?;
    }
    // the holes after all the standoffs, so that no standoff fills a hole again
    for (n, (x, y)) in holes(spec).into_iter().enumerate() {
        let n = n + 1;
        host.run(
            "solid.hole",
            json!({
                "position": point(x, y, 0.0), "type": "countersink", "diameter": mm(screw.clearance), "cs_diameter": mm(screw.countersink),
                "cs_angle": "90 deg", "depth": mm(spec.floor() + spec.standoff_height()), "targets": [body], "name": format!("{part} Screw Hole {n}")
            }),
        )?;
    }
    Ok(body)
}

/// The cover: four walls and the top, a groove for the base's lip, and over each mounting hole
/// a screw column from the ceiling down to just above the board, held to the walls by a corner
/// block or a web, with a pilot hole for the screw.
fn cover(host: &mut dyn Host, id: &str, spec: &CaseSpec) -> Result<String, HostError> {
    let part = cover_name(id);
    let screw = spec.screw.sizes();
    let body = tray(host, spec, &part, &part, spec.split(), spec.outside_height(), spec.top())?;
    // plastic.lip cuts a groove `height + gap` deep and `width + gap` wide
    host.run(
        "plastic.lip",
        json!({
            "face": rim_point(spec), "width": mm(spec.lip_width()), "height": mm(GROOVE_DEPTH - spec.joint_gap()), "gap": mm(spec.joint_gap()),
            "type": "groove", "side": "inside", "body": body, "name": format!("{part} Groove")
        }),
    )?;
    for (n, (x, y)) in holes(spec).into_iter().enumerate() {
        let n = n + 1;
        host.run(
            "solid.cylinder",
            json!({
                "base": point(x, y, spec.column_foot()), "diameter": mm(screw.column), "height": mm(spec.column_length()),
                "operation": "join", "targets": [body], "name": format!("{part} Column {n}")
            }),
        )?;
    }
    for (n, rect) in spec.hold_rects().into_iter().enumerate() {
        let n = n + 1;
        host.run(
            "solid.box",
            json!({
                "corner": point(rect.x0, rect.y0, spec.web_bottom()), "length": mm(rect.x1 - rect.x0), "width": mm(rect.y1 - rect.y0),
                "height": mm(spec.ceiling() - spec.web_bottom()), "operation": "join", "targets": [body], "name": format!("{part} Web {n}")
            }),
        )?;
    }
    // the pilot holes last: a web joined after its column's hole fills part of the hole again
    // (seen in a build: the cover came out a quarter of a pilot hole heavier at each block)
    for (n, (x, y)) in holes(spec).into_iter().enumerate() {
        let n = n + 1;
        host.run(
            "solid.hole",
            json!({
                "position": point(x, y, spec.column_foot()), "diameter": mm(screw.pilot), "depth": mm(spec.pilot_depth()),
                "targets": [body], "name": format!("{part} Pilot Hole {n}")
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
    let (mx, my) = spec.pattern_middle();
    host.run("body.print_face", json!({"body": base, "point": [mx, my, 0.0]}))?;
    // on the top above the front wall, where no opening in the top can be
    let place = spec.footprint();
    let on_top = [(place.x0 + place.x1) / 2.0, place.y0 + spec.wall() / 2.0, spec.outside_height()];
    host.run("body.print_face", json!({"body": cover, "point": on_top}))?;
    Ok((base, cover, features))
}

/// The whole case, in a new component named after its outside size: the base and the cover
/// assembled. The component that was active is active again afterwards.
pub fn case(host: &mut dyn Host, id: &str, spec: &CaseSpec, plan: &Plan) -> Result<Built, HostError> {
    let reply = host.run("component.create", json!({"name": spec.name(id)}))?;
    let component = reply["name"].as_str().map(str::to_string).unwrap_or_else(|| spec.name(id));
    let component_id = reply["component"].as_u64();
    let (base, cover, features) = bodies(host, id, spec, plan)?;
    host.run("component.activate.parent", json!({}))?;
    Ok(Built { component, component_id, base, cover, features })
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
pub fn rebuild(
    host: &mut dyn Host,
    id: &str,
    stored: &StoredCase,
    spec: &CaseSpec,
    plan: &Plan,
    anyway: bool,
) -> Result<Built, EntryError> {
    let list = host.run("component.list", json!({}))?;
    let components: Vec<&Value> = list["components"].as_array().into_iter().flatten().filter(|c| c["id"] != 0).collect();
    // by its id; a case stored without one by its name, when one component has it
    let by_name: Vec<&&Value> = components.iter().filter(|c| c["name"] == stored.component.as_str()).collect();
    let found = match stored.component_id {
        Some(component) => components.iter().find(|c| c["id"].as_u64() == Some(component)),
        None if by_name.len() == 1 => Some(by_name[0]),
        None => None,
    };
    let Some(component) = found else {
        return Err(EntryError::Refused(Refusal {
            field: "case",
            message: format!(
                "Case {id}'s component ({}) is no longer in the design, so the case cannot be built again: make a new one with Create Case.",
                stored.component
            ),
        }));
    };
    let component_id = component["id"].clone();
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
    host.run("component.activate", json!({"component": component_id}))?;
    let doomed: Vec<&String> = own.iter().chain(&theirs).collect();
    if !doomed.is_empty() {
        host.run("timeline.delete", json!({"features": doomed}))?;
    }
    let (base, cover, features) = bodies(host, id, spec, plan)?;
    host.run("component.activate.parent", json!({}))?;
    // the name follows the size, unless the person gave the component a name of their own
    let mut name = component["name"].as_str().unwrap_or(&stored.component).to_string();
    if name == stored.spec.name(id) && name != spec.name(id) {
        let reply = host.run("component.rename", json!({"component": component_id, "name": spec.name(id)}))?;
        name = reply["name"].as_str().map(str::to_string).unwrap_or_else(|| spec.name(id));
    }
    Ok(Built { component: name, component_id: component_id.as_u64(), base, cover, features })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;
    use case_math::field::*;
    use case_math::Screw;

    fn built(spec: CaseSpec) -> FakeHost {
        let mut host = FakeHost::default();
        let made = case(&mut host, "c1", &spec, &Plan::default()).unwrap();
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
                "c1 Base Corners",
                "c1 Base Shell",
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
                "c1 Cover Corners",
                "c1 Cover Shell",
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
        assert_eq!(host.calls[0].1, json!({"name": "c1 Case 91 x 62 x 26.6"}));
        assert_eq!(&host.commands()[31..], ["body.print_face", "body.print_face", "component.activate.parent"]);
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
        // hollowed from the top, picked at the middle of the hole pattern
        assert_eq!(
            host.feature("c1 Base Shell"),
            &json!({"faces": [[35.5, 31.0, 8.6]], "thickness": "2 mm", "body": "c1 Base", "name": "c1 Base Shell"})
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
                "position": ["64.5 mm", "55.5 mm", "0 mm"], "type": "countersink", "diameter": "2.9 mm", "cs_diameter": "5 mm", "cs_angle": "90 deg",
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
        assert_eq!(host.feature("c1 Cover Shell")["faces"], json!([[35.5, 31.0, 8.6]]));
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
            [&json!({"body": "c1 Base", "point": [35.5, 31.0, 0.0]}), &json!({"body": "c1 Cover", "point": [45.5, 1.0, 26.6]})]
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
    fn a_floor_thicker_than_the_wall_moves_the_underside_down() {
        let host = built(CaseSpec::default().with(&FLOOR, 3.0));
        // the block stands on z = 1; the split is at 3 + 5 + 1.6
        let block = host.feature("c1 Base Block");
        assert_eq!((&block["corner"], &block["height"]), (&json!(["0 mm", "0 mm", "1 mm"]), &json!("8.6 mm")));
        assert_eq!(
            host.feature("c1 Base Floor"),
            &json!({"faces": [[35.5, 31.0, 1.0]], "distance": "1 mm", "body": "c1 Base", "name": "c1 Base Floor"})
        );
        let place = |name: &str| host.features.iter().position(|f| f == name).unwrap();
        assert_eq!(place("c1 Base Floor"), place("c1 Base Shell") + 1);
        assert_eq!(host.feature("c1 Base Standoff 1")["base"][2], "3 mm");
    }

    #[test]
    fn a_floor_thinner_than_the_wall_moves_the_underside_up() {
        let host = built(CaseSpec::default().with(&WALL, 4.0).with(&FLOOR, 1.5));
        let block = host.feature("c1 Base Block");
        assert_eq!((&block["corner"][2], &block["height"]), (&json!("-2.5 mm"), &json!("10.6 mm")));
        let floor = host.feature("c1 Base Floor");
        assert_eq!((&floor["faces"], &floor["distance"]), (&json!([[37.5, 33.0, -2.5]]), &json!("-2.5 mm")));
    }

    #[test]
    fn a_top_of_its_own_moves_the_top_face() {
        let host = built(CaseSpec::default().with(&TOP, 1.0));
        // the block ends a wall above the ceiling (24.6 + 2), the top is then moved 1 inwards
        let block = host.feature("c1 Cover Block");
        assert_eq!((&block["corner"][2], &block["height"]), (&json!("8.6 mm"), &json!("18 mm")));
        assert_eq!(
            host.feature("c1 Cover Top"),
            &json!({"faces": [[35.5, 31.0, 26.6]], "distance": "-1 mm", "body": "c1 Cover", "name": "c1 Cover Top"})
        );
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
        assert_eq!((&hole["diameter"], &hole["cs_diameter"]), (&json!("3.4 mm"), &json!("6 mm")));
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
        let made = case(&mut host, "c1", &CaseSpec::default().with(&FLOOR, 3.0), &Plan::default()).unwrap();
        assert_eq!((made.base.as_str(), made.cover.as_str()), ("Body1", "Body2"));
        assert_eq!(host.feature("c1 Base Lip")["body"], "Body1");
        assert_eq!(host.feature("c1 Base Floor")["body"], "Body1");
        assert_eq!(host.feature("c1 Base Screw Hole 3")["targets"], json!(["Body1"]));
        assert_eq!(host.feature("c1 Cover Groove")["body"], "Body2");
        assert_eq!(host.feature("c1 Cover Web 2")["targets"], json!(["Body2"]));
        assert_eq!(host.all("body.print_face")[1]["body"], "Body2");
    }
}
