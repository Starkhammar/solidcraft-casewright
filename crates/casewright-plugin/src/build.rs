//! Building a case in SolidCraft. Every command shape here was first run headless on SolidCraft
//! 0.54.1 (docs/development.md, "What was verified").
//!
//! Where the case stands: the inside's corner at the world origin in X and Y, the outside's
//! underside at z = 0. The outside therefore runs from `-wall` to `inside + wall`.

use crate::host::{Host, HostError, HostErrorKind};
use case_math::BodySpec;
use serde_json::{json, Value};

/// The commands the plugin runs, which is the manifest's `runtime.commands` (pinned by
/// `manifest::the_manifest_lists_the_commands_the_plugin_runs_and_no_more`).
pub const COMMANDS: [&str; 7] =
    ["storage.get", "storage.set", "inspect.measure", "solid.box", "solid.fillet", "solid.shell", "solid.offset_face"];

/// A floor this close to the wall's thickness is the wall's: the shell alone makes it.
const SAME: f64 = 1e-6;

pub fn body_name(id: &str) -> String {
    format!("{id} Body")
}

/// A length as a build command takes it: with its unit. A plain number is read in the design's
/// own unit (inches in an inch design), while picked points are always millimetres, so a build
/// with plain numbers fails in any design that is not in millimetres.
pub fn mm(value: f64) -> String {
    // rounded to take off the float noise of a sum (59.62, not 59.620000000000005)
    format!("{} mm", (value * 1e6).round() / 1e6)
}

/// The name SolidCraft gave the body a command made. It is the name asked for unless another
/// body already has it; then SolidCraft names the new one itself (`Body1`), and every later
/// command and the reply must use that name.
fn made_body(command: &str, reply: &Value) -> Result<String, HostError> {
    reply["created_bodies"][0].as_str().map(str::to_string).ok_or_else(|| HostError {
        kind: HostErrorKind::Other,
        message: format!("{command} did not say which body it made: {reply}"),
    })
}

/// The plain body, an open-topped tray named `<id> Body`: a block, its four upright edges
/// rounded (left out at radius 0, which solid.fillet refuses), shelled open at the top.
///
/// solid.shell takes one thickness, so the floor comes out as thick as the wall. For another
/// floor the block is made `wall + inside height` tall and stood at z = floor - wall, and after
/// the shell its underside is moved to z = 0 with solid.offset_face (outwards for a thicker
/// floor, inwards for a thinner one). The underside is moved, not the floor inside, because the
/// shell then never meets a block lower than its own wall (wall 10, floor 0.8, inside height 5:
/// a block 5.8 tall is refused by solid.shell, "the wall is too thick").
///
/// Returns the body's name as SolidCraft has it.
pub fn body(host: &mut dyn Host, id: &str, spec: &BodySpec) -> Result<String, HostError> {
    let (wall, floor) = (spec.wall, spec.floor);
    let own_floor = (floor - wall).abs() > SAME;
    let bottom = if own_floor { floor - wall } else { 0.0 };
    let top = spec.outside_height();
    let (x0, x1) = (-wall, spec.inside_length + wall);
    let (y0, y1) = (-wall, spec.inside_width + wall);
    let centre = (spec.inside_length / 2.0, spec.inside_width / 2.0);

    let reply = host.run(
        "solid.box",
        json!({
            "corner": [mm(x0), mm(y0), mm(bottom)], "length": mm(spec.outside_length()), "width": mm(spec.outside_width()),
            "height": mm(top - bottom), "name": format!("{id} Block"), "body_name": body_name(id)
        }),
    )?;
    let body = made_body("solid.box", &reply)?;
    let radius = spec.corner_radius;
    if radius > 0.0 {
        let z = (bottom + top) / 2.0;
        host.run(
            "solid.fillet",
            json!({
                "edges": [[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]], "radius": mm(radius),
                "body": body, "name": format!("{id} Corners")
            }),
        )?;
    }
    host.run(
        "solid.shell",
        json!({"faces": [[centre.0, centre.1, top]], "thickness": mm(wall), "body": body, "name": format!("{id} Shell")}),
    )?;
    if own_floor {
        host.run(
            "solid.offset_face",
            json!({"faces": [[centre.0, centre.1, bottom]], "distance": mm(floor - wall), "body": body, "name": format!("{id} Floor")}),
        )?;
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn built(spec: BodySpec) -> FakeHost {
        let mut host = FakeHost::default();
        assert_eq!(body(&mut host, "c1", &spec).unwrap(), "c1 Body");
        host
    }

    #[test]
    fn the_default_body_is_a_block_rounded_and_shelled() {
        let host = built(BodySpec::default());
        assert_eq!(host.commands(), ["solid.box", "solid.fillet", "solid.shell"]);
        assert_eq!(
            host.calls[0].1,
json!({"corner": ["-2 mm", "-2 mm", "0 mm"], "length": "91 mm", "width": "62 mm", "height": "35 mm", "name": "c1 Block", "body_name": "c1 Body"})
        );
        assert_eq!(
            host.calls[1].1,
            json!({"edges": [[-2.0, -2.0, 17.5], [89.0, -2.0, 17.5], [-2.0, 60.0, 17.5], [89.0, 60.0, 17.5]], "radius": "3 mm", "body": "c1 Body", "name": "c1 Corners"})
        );
        assert_eq!(host.calls[2].1, json!({"faces": [[43.5, 29.0, 35.0]], "thickness": "2 mm", "body": "c1 Body", "name": "c1 Shell"}));
    }

    #[test]
    fn radius_0_leaves_the_fillet_out() {
        let host = built(BodySpec { corner_radius: 0.0, ..BodySpec::default() });
        assert_eq!(host.commands(), ["solid.box", "solid.shell"]);
    }

    #[test]
    fn a_floor_thicker_than_the_wall_moves_the_underside_down() {
        let host = built(BodySpec { floor: 3.0, ..BodySpec::default() });
        assert_eq!(host.commands(), ["solid.box", "solid.fillet", "solid.shell", "solid.offset_face"]);
        let block = host.params_of("solid.box");
        // the block stands on z = 1 and is wall + inside height tall; its top is the case's
        assert_eq!((&block["corner"], &block["height"]), (&json!(["-2 mm", "-2 mm", "1 mm"]), &json!("35 mm")));
        assert_eq!(host.params_of("solid.fillet")["edges"][0], json!([-2.0, -2.0, 18.5]));
        assert_eq!(host.params_of("solid.shell")["faces"], json!([[43.5, 29.0, 36.0]]));
        assert_eq!(
            host.params_of("solid.offset_face"),
            &json!({"faces": [[43.5, 29.0, 1.0]], "distance": "1 mm", "body": "c1 Body", "name": "c1 Floor"})
        );
    }

    #[test]
    fn a_floor_thinner_than_the_wall_moves_the_underside_up() {
        let host = built(BodySpec { wall: 4.0, floor: 1.0, ..BodySpec::default() });
        let block = host.params_of("solid.box");
        assert_eq!((&block["corner"], &block["height"]), (&json!(["-4 mm", "-4 mm", "-3 mm"]), &json!("37 mm")));
        let floor = host.params_of("solid.offset_face");
        assert_eq!((&floor["faces"], &floor["distance"]), (&json!([[43.5, 29.0, -3.0]]), &json!("-3 mm")));
    }

    /// The block the shell hollows is always taller than its wall (see `body`).
    #[test]
    fn the_shelled_block_is_never_lower_than_its_wall() {
        let host = built(BodySpec { inside_length: 10.0, inside_width: 10.0, inside_height: 5.0, wall: 10.0, floor: 0.8, corner_radius: 15.0 });
        assert_eq!(host.params_of("solid.box")["height"], "15 mm");
    }

    #[test]
    fn lengths_carry_their_unit_and_no_float_noise() {
        assert_eq!(mm(59.620000000000005), "59.62 mm");
        assert_eq!(mm(-0.8), "-0.8 mm");
        assert_eq!(mm(0.0), "0 mm");
        // every length of every command is a text with its unit; only picks are plain numbers
        let host = built(BodySpec { wall: 0.81, floor: 3.0, ..BodySpec::default() });
        for (command, params) in &host.calls {
            for (key, value) in params.as_object().unwrap() {
                let lengths: Vec<&Value> = match key.as_str() {
                    "corner" => value.as_array().unwrap().iter().collect(),
                    "length" | "width" | "height" | "radius" | "thickness" | "distance" => vec![value],
                    _ => continue,
                };
                for length in lengths {
                    assert!(length.as_str().is_some_and(|text| text.ends_with(" mm")), "{command} {key}: {length}");
                }
            }
        }
    }

    /// Another body already has the name: SolidCraft names the new one itself, and the later
    /// commands pick on that body.
    #[test]
    fn a_name_already_taken_is_followed() {
        let mut host = FakeHost { bodies: vec!["c1 Body".into()], ..FakeHost::default() };
        let name = body(&mut host, "c1", &BodySpec { floor: 3.0, ..BodySpec::default() }).unwrap();
        assert_eq!(name, "Body1");
        for command in ["solid.fillet", "solid.shell", "solid.offset_face"] {
            assert_eq!(host.params_of(command)["body"], "Body1", "{command}");
        }
    }
}
