//! Building a case in SolidCraft. Every command shape here was first run headless on SolidCraft
//! 0.54.1 (docs/development.md, "What was verified").
//!
//! Where the case stands: the inside's corner at the world origin in X and Y, the outside's
//! underside at z = 0. The outside therefore runs from `-wall` to `inside + wall`.

use crate::host::{Host, HostError};
use case_math::BodySpec;
use serde_json::json;

/// The commands the plugin runs, which is the manifest's `runtime.commands` (pinned by
/// `manifest::the_manifest_lists_the_commands_the_plugin_runs_and_no_more`).
pub const COMMANDS: [&str; 6] = ["storage.get", "storage.set", "solid.box", "solid.fillet", "solid.shell", "solid.offset_face"];

/// A floor this close to the wall's thickness is the wall's: the shell alone makes it.
const SAME: f64 = 1e-6;

pub fn body_name(id: &str) -> String {
    format!("{id} Body")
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
pub fn body(host: &mut dyn Host, id: &str, spec: &BodySpec) -> Result<(), HostError> {
    let body = body_name(id);
    let (wall, floor) = (spec.wall, spec.floor);
    let own_floor = (floor - wall).abs() > SAME;
    let bottom = if own_floor { floor - wall } else { 0.0 };
    let top = spec.outside_height();
    let (x0, x1) = (-wall, spec.inside_length + wall);
    let (y0, y1) = (-wall, spec.inside_width + wall);
    let centre = (spec.inside_length / 2.0, spec.inside_width / 2.0);

    host.run(
        "solid.box",
        json!({
            "corner": [x0, y0, bottom], "length": spec.outside_length(), "width": spec.outside_width(), "height": top - bottom,
            "name": format!("{id} Block"), "body_name": body
        }),
    )?;
    let radius = spec.built_corner_radius();
    if radius > 0.0 {
        let z = (bottom + top) / 2.0;
        host.run(
            "solid.fillet",
            json!({
                "edges": [[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]], "radius": radius,
                "body": body, "name": format!("{id} Corners")
            }),
        )?;
    }
    host.run(
        "solid.shell",
        json!({"faces": [[centre.0, centre.1, top]], "thickness": wall, "body": body, "name": format!("{id} Shell")}),
    )?;
    if own_floor {
        host.run(
            "solid.offset_face",
            json!({"faces": [[centre.0, centre.1, bottom]], "distance": floor - wall, "body": body, "name": format!("{id} Floor")}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn built(spec: BodySpec) -> FakeHost {
        let mut host = FakeHost::default();
        body(&mut host, "c1", &spec).unwrap();
        host
    }

    #[test]
    fn the_default_body_is_a_block_rounded_and_shelled() {
        let host = built(BodySpec::default());
        assert_eq!(host.commands(), ["solid.box", "solid.fillet", "solid.shell"]);
        assert_eq!(
            host.calls[0].1,
            json!({"corner": [-2.0, -2.0, 0.0], "length": 91.0, "width": 62.0, "height": 35.0, "name": "c1 Block", "body_name": "c1 Body"})
        );
        assert_eq!(
            host.calls[1].1,
            json!({"edges": [[-2.0, -2.0, 17.5], [89.0, -2.0, 17.5], [-2.0, 60.0, 17.5], [89.0, 60.0, 17.5]], "radius": 3.0, "body": "c1 Body", "name": "c1 Corners"})
        );
        assert_eq!(host.calls[2].1, json!({"faces": [[43.5, 29.0, 35.0]], "thickness": 2.0, "body": "c1 Body", "name": "c1 Shell"}));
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
        assert_eq!((&block["corner"], &block["height"]), (&json!([-2.0, -2.0, 1.0]), &json!(35.0)));
        assert_eq!(host.params_of("solid.fillet")["edges"][0], json!([-2.0, -2.0, 18.5]));
        assert_eq!(host.params_of("solid.shell")["faces"], json!([[43.5, 29.0, 36.0]]));
        assert_eq!(
            host.params_of("solid.offset_face"),
            &json!({"faces": [[43.5, 29.0, 1.0]], "distance": 1.0, "body": "c1 Body", "name": "c1 Floor"})
        );
    }

    #[test]
    fn a_floor_thinner_than_the_wall_moves_the_underside_up() {
        let host = built(BodySpec { wall: 4.0, floor: 1.0, ..BodySpec::default() });
        let block = host.params_of("solid.box");
        assert_eq!((&block["corner"], &block["height"]), (&json!([-4.0, -4.0, -3.0]), &json!(37.0)));
        let floor = host.params_of("solid.offset_face");
        assert_eq!((&floor["faces"], &floor["distance"]), (&json!([[43.5, 29.0, -3.0]]), &json!(-3.0)));
    }

    /// The block the shell hollows is always taller than its wall (see `body`).
    #[test]
    fn the_shelled_block_is_never_lower_than_its_wall() {
        let host = built(BodySpec { inside_length: 10.0, inside_width: 10.0, inside_height: 5.0, wall: 10.0, floor: 0.8, corner_radius: 15.0 });
        let height = host.params_of("solid.box")["height"].as_f64().unwrap();
        assert_eq!(height, 15.0);
    }

    #[test]
    fn the_fillet_is_built_no_larger_than_fits() {
        let host = built(BodySpec { corner_radius: 31.0 + 1e-12, ..BodySpec::default() });
        assert_eq!(host.params_of("solid.fillet")["radius"], json!(31.0));
    }
}
