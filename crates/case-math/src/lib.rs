//! The rules of a Casewright case, without SolidCraft: the fields of Create Case with their
//! ranges, the sizes that follow from them, and every refusal with its message.
//!
//! A command SolidCraft refuses ends a plugin's run and cannot be caught, so every refusal is
//! decided here, before the first build command. Each limit comes from a build that was tried on
//! SolidCraft 0.54.1 (`solidcraft-cli run`, headless) and is tied to a test below, and to a
//! plugin case under `casewright/tests/` where the case runs the real build.

use std::f64::consts::PI;

/// A number field of Create Case: its key in the parameters, its title as the dialog shows it,
/// its range in millimetres (both ends allowed) and its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub title: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// What the range in the field's description says beyond the two numbers, if anything.
    pub range_note: &'static str,
}

pub const INSIDE_LENGTH: Field =
    Field { key: "inside_length", title: "Inside length", min: 10.0, max: 400.0, default: 87.0, range_note: "" };
pub const INSIDE_WIDTH: Field =
    Field { key: "inside_width", title: "Inside width", min: 10.0, max: 400.0, default: 58.0, range_note: "" };
pub const INSIDE_HEIGHT: Field =
    Field { key: "inside_height", title: "Inside height", min: 5.0, max: 300.0, default: 33.0, range_note: "" };
/// SolidCraft shells a wall of 0.01 mm without complaint (the spike); 0.8 mm is two lines of a
/// 0.4 mm nozzle, the thinnest wall worth printing.
pub const WALL: Field = Field { key: "wall", title: "Wall", min: 0.8, max: 10.0, default: 2.0, range_note: "" };
pub const FLOOR: Field = Field { key: "floor", title: "Floor", min: 0.8, max: 10.0, default: 2.0, range_note: "" };
pub const CORNER_RADIUS: Field = Field {
    key: "corner_radius",
    title: "Outside corner radius",
    min: 0.0,
    max: 50.0,
    default: 3.0,
    range_note: ", and at most half the shorter outside side",
};

/// The fields in the order the dialog shows them, which is also the order they are checked in.
pub const FIELDS: [Field; 6] = [INSIDE_LENGTH, INSIDE_WIDTH, INSIDE_HEIGHT, WALL, FLOOR, CORNER_RADIUS];

/// A value the plugin does not build: the field it belongs to and the whole message for the
/// person, in the form `Wall 0.3 mm is too small: use 0.8 to 10 mm.`
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub field: &'static str,
    pub message: String,
}

/// A value as the person gave it: the shortest text that reads back as the same number, so that
/// a value just outside a range never shows as the limit itself (10.0001, not 10).
fn shown(value: f64) -> String {
    format!("{value}")
}

/// A limit as a message shows it: at most three decimals, rounded down, so that the number shown
/// is itself allowed.
fn shown_limit(limit: f64) -> String {
    format!("{}", ((limit + 1e-9) * 1000.0).floor() / 1000.0)
}

impl Field {
    /// The range as the field's description ends with it and as a refusal names it.
    pub fn range(&self) -> String {
        format!("{} to {} mm", shown(self.min), shown(self.max))
    }

    /// Refuses a value outside the range, or one that is not a number.
    pub fn check(&self, value: f64) -> Result<(), Refusal> {
        let refuse = |message: String| Err(Refusal { field: self.key, message });
        if !value.is_finite() {
            return refuse(format!("{} must be a number: use {}.", self.title, self.range()));
        }
        if value < self.min {
            return refuse(format!("{} {} mm is too small: use {}.", self.title, shown(value), self.range()));
        }
        if value > self.max {
            return refuse(format!("{} {} mm is too large: use {}.", self.title, shown(value), self.range()));
        }
        Ok(())
    }
}

/// The plain body of a case: an open-topped tray. All sizes in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodySpec {
    pub inside_length: f64,
    pub inside_width: f64,
    pub inside_height: f64,
    pub wall: f64,
    pub floor: f64,
    pub corner_radius: f64,
}

impl Default for BodySpec {
    fn default() -> Self {
        BodySpec {
            inside_length: INSIDE_LENGTH.default,
            inside_width: INSIDE_WIDTH.default,
            inside_height: INSIDE_HEIGHT.default,
            wall: WALL.default,
            floor: FLOOR.default,
            corner_radius: CORNER_RADIUS.default,
        }
    }
}

/// How far above its largest value a corner radius is still taken as that value (a number typed
/// as the limit a message named, off by rounding).
const RADIUS_SLACK: f64 = 1e-9;

impl BodySpec {
    /// The value of a field, by its key.
    pub fn value(&self, field: &Field) -> f64 {
        match field.key {
            "inside_length" => self.inside_length,
            "inside_width" => self.inside_width,
            "inside_height" => self.inside_height,
            "wall" => self.wall,
            "floor" => self.floor,
            "corner_radius" => self.corner_radius,
            other => unreachable!("no field {other}"),
        }
    }

    pub fn outside_length(&self) -> f64 {
        self.inside_length + 2.0 * self.wall
    }

    pub fn outside_width(&self) -> f64 {
        self.inside_width + 2.0 * self.wall
    }

    pub fn outside_height(&self) -> f64 {
        self.floor + self.inside_height
    }

    /// The largest outside corner radius SolidCraft's fillet takes on this outline: half the
    /// shorter outside side, where the two rounds of that side meet.
    pub fn largest_corner_radius(&self) -> f64 {
        self.outside_length().min(self.outside_width()) / 2.0
    }

    /// The radius the fillet is built with: the one asked, held to the largest that fits.
    pub fn built_corner_radius(&self) -> f64 {
        self.corner_radius.min(self.largest_corner_radius())
    }

    /// The radius of the inside corners: the shell follows the outside round one wall further
    /// in, and the inside corners are sharp when the radius is no larger than the wall.
    pub fn inside_corner_radius(&self) -> f64 {
        (self.built_corner_radius() - self.wall).max(0.0)
    }

    /// The body's volume in mm³: the outside block less the hollow.
    pub fn volume(&self) -> f64 {
        // a square corner rounded with radius r loses (4 - pi) r² over the four corners
        let lost = |r: f64| (4.0 - PI) * r * r;
        let outside = self.outside_length() * self.outside_width() - lost(self.built_corner_radius());
        let inside = self.inside_length * self.inside_width - lost(self.inside_corner_radius());
        outside * self.outside_height() - inside * self.inside_height
    }

    /// Every refusal, decided before anything is built: each field's range in dialog order, then
    /// the rule that ties the corner radius to the outline.
    pub fn check(&self) -> Result<(), Refusal> {
        for field in &FIELDS {
            field.check(self.value(field))?;
        }
        // Radius against half the shorter outside side. Built on SolidCraft 0.54.1 with the
        // default case (outside 91 x 62): radius 30.99 and 31 build (at 31 the short ends are
        // half circles), 31.01 is refused by solid.fillet with "the fillet is larger than the
        // faces beside its edges allow ... the largest radius that fits is 31 mm"; with wall 0.8
        // (outside 88.6 x 59.6) radius 29.8 builds and 31 is refused, "the largest radius that
        // fits is 29.8 mm". Tests: `the_radius_stops_at_half_the_shorter_outside_side`, plugin
        // cases `radius-half-the-width` and `refuses-radius-over-half-the-width`.
        //
        // Radius against wall: no limit. With wall 2, radius 0.01, 0.1, 1, 2 (inside corners
        // sharp), 2.01 and 3 (inside corners round) all build to the calculated volume; with
        // wall 10, radius 5, 12 and 39. Test: `any_radius_goes_with_any_wall`.
        let largest = self.largest_corner_radius();
        if self.corner_radius > largest + RADIUS_SLACK {
            let (side, name) = if self.outside_width() <= self.outside_length() {
                (self.outside_width(), "width")
            } else {
                (self.outside_length(), "length")
            };
            return Err(Refusal {
                field: CORNER_RADIUS.key,
                message: format!(
                    "{} {} mm is too large for the {} mm outside {name}: use {} to {} mm.",
                    CORNER_RADIUS.title,
                    shown(self.corner_radius),
                    shown_limit(side),
                    shown(CORNER_RADIUS.min),
                    shown_limit(largest.min(CORNER_RADIUS.max)),
                ),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A case with one field given another value.
    fn set(mut spec: BodySpec, field: &Field, value: f64) -> BodySpec {
        match field.key {
            "inside_length" => spec.inside_length = value,
            "inside_width" => spec.inside_width = value,
            "inside_height" => spec.inside_height = value,
            "wall" => spec.wall = value,
            "floor" => spec.floor = value,
            "corner_radius" => spec.corner_radius = value,
            other => panic!("no field {other}"),
        }
        spec
    }

    /// The default case with one field given another value.
    fn with(field: &Field, value: f64) -> BodySpec {
        set(BodySpec::default(), field, value)
    }

    /// A case with room for a corner radius of 50, so that a field's own range decides.
    fn roomy() -> BodySpec {
        BodySpec { inside_length: 200.0, inside_width: 200.0, ..BodySpec::default() }
    }

    fn refused(spec: &BodySpec) -> Refusal {
        spec.check().expect_err("should be refused")
    }

    #[test]
    fn the_defaults_are_the_brief_s() {
        let spec = BodySpec::default();
        assert_eq!(
            (spec.inside_length, spec.inside_width, spec.inside_height, spec.wall, spec.floor, spec.corner_radius),
            (87.0, 58.0, 33.0, 2.0, 2.0, 3.0)
        );
        assert_eq!(spec.check(), Ok(()));
    }

    #[test]
    fn the_outside_is_the_inside_plus_walls_and_floor() {
        let spec = BodySpec::default();
        assert_eq!((spec.outside_length(), spec.outside_width(), spec.outside_height()), (91.0, 62.0, 35.0));
        let spec = BodySpec { wall: 3.0, floor: 1.0, ..BodySpec::default() };
        assert_eq!((spec.outside_length(), spec.outside_width(), spec.outside_height()), (93.0, 64.0, 34.0));
    }

    #[test]
    fn the_inside_corners_are_a_wall_smaller_or_sharp() {
        assert_eq!(BodySpec::default().inside_corner_radius(), 1.0);
        assert_eq!(BodySpec { corner_radius: 2.0, ..BodySpec::default() }.inside_corner_radius(), 0.0);
        assert_eq!(BodySpec { corner_radius: 1.0, ..BodySpec::default() }.inside_corner_radius(), 0.0);
        assert_eq!(BodySpec { corner_radius: 0.0, ..BodySpec::default() }.inside_corner_radius(), 0.0);
    }

    /// The volumes SolidCraft 0.54.1 measured (`inspect.measure`) for bodies built as the plugin
    /// builds them; the plugin cases hold all but the last to the real build.
    #[test]
    fn the_volume_is_the_one_solidcraft_measures() {
        let cases = [
            (BodySpec::default(), 30709.929),
            (BodySpec { corner_radius: 0.0, ..BodySpec::default() }, 30952.000),
            (BodySpec { wall: 10.0, floor: 0.8, corner_radius: 12.0, ..BodySpec::default() }, 111512.070),
            (BodySpec { floor: 3.0, ..BodySpec::default() }, 36344.203),
            (BodySpec { corner_radius: 31.0, ..BodySpec::default() }, 25902.848),
            (BodySpec { corner_radius: 2.0, ..BodySpec::default() }, 30831.823),
            (BodySpec { floor: 0.8, ..BodySpec::default() }, 23948.800),
        ];
        for (spec, measured) in cases {
            assert!((spec.volume() - measured).abs() < 0.001, "{spec:?}: {} against {measured}", spec.volume());
        }
    }

    #[test]
    fn every_range_takes_both_its_ends() {
        for field in &FIELDS {
            for end in [field.min, field.max] {
                // square corners where the field itself makes the outline small
                let spec = BodySpec { corner_radius: 0.0, ..set(roomy(), field, end) };
                let spec = if field.key == "corner_radius" { set(roomy(), field, end) } else { spec };
                assert_eq!(spec.check(), Ok(()), "{} {end}", field.title);
            }
        }
    }

    #[test]
    fn every_range_refuses_just_outside_with_its_message() {
        let expected = [
            ("inside_length", 9.99, "Inside length 9.99 mm is too small: use 10 to 400 mm."),
            ("inside_length", 400.01, "Inside length 400.01 mm is too large: use 10 to 400 mm."),
            ("inside_width", 9.99, "Inside width 9.99 mm is too small: use 10 to 400 mm."),
            ("inside_width", 400.01, "Inside width 400.01 mm is too large: use 10 to 400 mm."),
            ("inside_height", 4.99, "Inside height 4.99 mm is too small: use 5 to 300 mm."),
            ("inside_height", 300.01, "Inside height 300.01 mm is too large: use 5 to 300 mm."),
            ("wall", 0.3, "Wall 0.3 mm is too small: use 0.8 to 10 mm."),
            ("wall", 10.01, "Wall 10.01 mm is too large: use 0.8 to 10 mm."),
            ("floor", 0.79, "Floor 0.79 mm is too small: use 0.8 to 10 mm."),
            ("floor", 10.01, "Floor 10.01 mm is too large: use 0.8 to 10 mm."),
            ("corner_radius", -0.01, "Outside corner radius -0.01 mm is too small: use 0 to 50 mm."),
            ("corner_radius", 50.01, "Outside corner radius 50.01 mm is too large: use 0 to 50 mm."),
        ];
        // every field at both ends, none forgotten
        for field in &FIELDS {
            assert_eq!(expected.iter().filter(|(key, ..)| *key == field.key).count(), 2, "{}", field.title);
        }
        for (key, value, message) in expected {
            let field = FIELDS.iter().find(|f| f.key == key).unwrap();
            assert_eq!(refused(&set(roomy(), field, value)), Refusal { field: field.key, message: message.into() });
        }
    }

    #[test]
    fn a_value_just_past_a_limit_is_not_shown_as_the_limit() {
        let message = refused(&with(&WALL, 10.000001)).message;
        assert_eq!(message, "Wall 10.000001 mm is too large: use 0.8 to 10 mm.");
    }

    #[test]
    fn a_value_that_is_no_number_is_refused() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(refused(&with(&FLOOR, value)).message, "Floor must be a number: use 0.8 to 10 mm.");
        }
    }

    #[test]
    fn the_first_field_out_of_range_is_the_one_named() {
        let spec = BodySpec { inside_width: 5.0, wall: 0.1, corner_radius: 90.0, ..BodySpec::default() };
        assert_eq!(refused(&spec).field, "inside_width");
    }

    /// Builds on SolidCraft 0.54.1: default case, radius 30.99 and 31 build, 31.01 is refused by
    /// solid.fillet ("the largest radius that fits is 31 mm"); wall 0.8, radius 29.8 builds.
    #[test]
    fn the_radius_stops_at_half_the_shorter_outside_side() {
        let radius = |r: f64| BodySpec { corner_radius: r, ..BodySpec::default() };
        assert_eq!(radius(30.99).check(), Ok(()));
        assert_eq!(radius(31.0).check(), Ok(()));
        assert_eq!(
            refused(&radius(31.01)),
            Refusal {
                field: "corner_radius",
                message: "Outside corner radius 31.01 mm is too large for the 62 mm outside width: use 0 to 31 mm.".into()
            }
        );
        let thin = |r: f64| BodySpec { wall: 0.8, corner_radius: r, ..BodySpec::default() };
        assert_eq!(thin(29.8).check(), Ok(()));
        assert_eq!(
            refused(&thin(31.0)).message,
            "Outside corner radius 31 mm is too large for the 59.6 mm outside width: use 0 to 29.8 mm."
        );
        // the shorter side may be the length
        let turned = BodySpec { inside_length: 20.0, inside_width: 100.0, corner_radius: 13.0, ..BodySpec::default() };
        assert_eq!(
            refused(&turned).message,
            "Outside corner radius 13 mm is too large for the 24 mm outside length: use 0 to 12 mm."
        );
    }

    #[test]
    fn the_largest_radius_a_message_names_never_passes_the_field_s_range() {
        // outside 204 x 204: half is 102, but the field stops at 50, and its own range refuses
        let spec = BodySpec { inside_length: 200.0, inside_width: 200.0, corner_radius: 60.0, ..BodySpec::default() };
        assert_eq!(refused(&spec).message, "Outside corner radius 60 mm is too large: use 0 to 50 mm.");
    }

    /// A limit typed as a message showed it is taken, and built with the exact largest radius.
    #[test]
    fn a_radius_a_rounding_error_past_the_limit_is_built_at_the_limit() {
        let spec = BodySpec { corner_radius: 31.0 + 1e-12, ..BodySpec::default() };
        assert_eq!(spec.check(), Ok(()));
        assert_eq!(spec.built_corner_radius(), 31.0);
    }

    /// Builds on SolidCraft 0.54.1: wall 2 with radius 0.01, 0.1, 1, 2, 2.01, 3; wall 10 with
    /// radius 5, 12, 39: all built to the calculated volume, so the wall sets no limit.
    #[test]
    fn any_radius_goes_with_any_wall() {
        for (wall, radius) in [(2.0, 0.01), (2.0, 0.1), (2.0, 1.0), (2.0, 2.0), (2.0, 2.01), (2.0, 3.0), (10.0, 5.0), (10.0, 12.0), (10.0, 39.0)] {
            let spec = BodySpec { wall, corner_radius: radius, ..BodySpec::default() };
            assert_eq!(spec.check(), Ok(()), "wall {wall}, radius {radius}");
        }
    }

    #[test]
    fn a_field_s_range_reads_as_its_description_ends() {
        assert_eq!(WALL.range(), "0.8 to 10 mm");
        assert_eq!(INSIDE_HEIGHT.range(), "5 to 300 mm");
        assert_eq!(CORNER_RADIUS.range(), "0 to 50 mm");
    }
}
