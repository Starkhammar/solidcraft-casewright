//! The number fields of Create Case: key, title, range and default.

use crate::{shown, Refusal};

/// A number field of Create Case: its key in the parameters, its title as the dialog shows it,
/// its range in millimetres (both ends allowed) and its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    /// Its place in [`FIELDS`] and in a case's values.
    pub index: usize,
    pub key: &'static str,
    pub title: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// What the range in the field's description says beyond the two numbers, if anything.
    pub range_note: &'static str,
}

pub(crate) const fn field(index: usize, key: &'static str, title: &'static str, min: f64, max: f64, default: f64) -> Field {
    Field { index, key, title, min, max, default, range_note: "" }
}

pub const BOARD_LENGTH: Field = field(0, "board_length", "Board length", 10.0, 400.0, 85.0);
pub const BOARD_WIDTH: Field = field(1, "board_width", "Board width", 10.0, 400.0, 56.0);
pub const BOARD_THICKNESS: Field = field(2, "board_thickness", "Board thickness", 0.4, 5.0, 1.6);
pub const HOLE_SPACING_ALONG: Field = field(3, "hole_spacing_along", "Hole spacing along the length", 8.0, 390.0, 58.0);
pub const HOLE_SPACING_ACROSS: Field = field(4, "hole_spacing_across", "Hole spacing across the width", 8.0, 390.0, 49.0);
pub const HOLE_OFFSET_ALONG: Field = field(5, "hole_offset_along", "First hole from the corner, along", 1.0, 200.0, 3.5);
pub const HOLE_OFFSET_ACROSS: Field = field(6, "hole_offset_across", "First hole from the corner, across", 1.0, 200.0, 3.5);
/// The diameter of the board's mounting holes. Under 2 mm (an Arduino Nano's 1.65 to 1.8, a
/// Micro's 1.2) no board screw goes through: the standoff carries a locating pin instead. The
/// default takes any board screw offered (an M3 clearance hole, as on the Arduino boards).
pub const HOLE_DIAMETER: Field = field(7, "hole_diameter", "Board hole diameter", 1.0, 6.0, 3.2);
/// The part of the board's length at its far (Right) end that nothing may press on, such as an
/// ESP32 module's antenna past the board: pressers hold that end from the long sides inside it.
pub const OVERHANG: Field = field(8, "overhang", "Overhang at the far end", 0.0, 30.0, 0.0);
pub const STANDOFF_HEIGHT: Field = field(9, "standoff_height", "Standoff height", 1.0, 50.0, 5.0);
pub const ROOM_ABOVE: Field = field(10, "room_above", "Room above the board", 5.0, 300.0, 16.0);
/// How far above the board's top an add-on stacked on spacers starts (its board's underside).
pub const ADDON_SPACING: Field = field(11, "addon_spacing", "Add-on spacing", 0.0, 100.0, 8.0);
/// How tall the add-on's parts stand above its own board; for a fan or heatsink, its whole height
/// above the board.
pub const ADDON_HEIGHT: Field = field(12, "addon_height", "Add-on height", 0.0, 200.0, 5.0);
pub const CLEARANCE: Field = field(13, "clearance", "Clearance round the board", 0.2, 10.0, 1.0);
/// The joint needs 1.6 mm of wall and the gap (see `CaseSpec::settled`), so with the smallest
/// gap the thinnest wall is 1.7.
pub const WALL: Field = field(14, "wall", "Wall", 1.7, 10.0, 2.0);
pub const FLOOR: Field = field(15, "floor", "Floor", 0.8, 10.0, 2.0);
pub const TOP: Field = field(16, "top", "Top", 0.8, 10.0, 2.0);
pub const CORNER_RADIUS: Field = Field {
    range_note: ", and no more than the outline and the screw columns leave room for",
    ..field(17, "corner_radius", "Outside corner radius", 0.0, 50.0, 3.0)
};
pub const JOINT_GAP: Field = field(18, "joint_gap", "Joint gap", 0.1, 0.5, 0.2);
pub const POS_X: Field = field(19, "pos_x", "Position X", -10000.0, 10000.0, 0.0);
pub const POS_Y: Field = field(20, "pos_y", "Position Y", -10000.0, 10000.0, 0.0);
/// Room of the person's own at each side of the board, beyond the clearance, for cables or a
/// battery; and above the board, beyond the room the board and its add-on need.
pub const EXTRA_FRONT: Field = field(21, "extra_front", "Extra room at the Front", 0.0, 200.0, 0.0);
pub const EXTRA_BACK: Field = field(22, "extra_back", "Extra room at the Back", 0.0, 200.0, 0.0);
pub const EXTRA_LEFT: Field = field(23, "extra_left", "Extra room at the Left", 0.0, 200.0, 0.0);
pub const EXTRA_RIGHT: Field = field(24, "extra_right", "Extra room at the Right", 0.0, 200.0, 0.0);
pub const EXTRA_ABOVE: Field = field(25, "extra_above", "Extra room above", 0.0, 200.0, 0.0);

/// The number fields, in the order they are checked in (the dialog's order; the board screw,
/// which is a choice, stands between the hole fields and the standoff height there).
pub const FIELDS: [Field; 26] = [
    BOARD_LENGTH,
    BOARD_WIDTH,
    BOARD_THICKNESS,
    HOLE_SPACING_ALONG,
    HOLE_SPACING_ACROSS,
    HOLE_OFFSET_ALONG,
    HOLE_OFFSET_ACROSS,
    HOLE_DIAMETER,
    OVERHANG,
    STANDOFF_HEIGHT,
    ROOM_ABOVE,
    ADDON_SPACING,
    ADDON_HEIGHT,
    CLEARANCE,
    WALL,
    FLOOR,
    TOP,
    CORNER_RADIUS,
    JOINT_GAP,
    POS_X,
    POS_Y,
    EXTRA_FRONT,
    EXTRA_BACK,
    EXTRA_LEFT,
    EXTRA_RIGHT,
    EXTRA_ABOVE,
];

/// The key of the board screw, a choice.
pub const BOARD_SCREW_KEY: &str = "board_screw";
pub const BOARD_SCREW_TITLE: &str = "Board screw";

/// The key and title of the choice of how the holes are given, and of the list of holes.
pub const HOLES_KEY: &str = "holes";
pub const HOLES_TITLE: &str = "Holes";
pub const HOLE_LIST_KEY: &str = "hole_list";
pub const HOLE_LIST_TITLE: &str = "Hole list";

/// The smallest corner radius other than 0 (square corners). Radius 0.1 builds with the walls
/// tried (plugin case `radius-a-tenth`); a radius below a tenth cannot be told from a square
/// corner in print.
pub const SMALLEST_RADIUS: f64 = 0.1;

/// The corner radius's range up to a largest value: 0 for square corners, or a real round.
pub(crate) fn radius_range(largest: f64) -> String {
    if largest < SMALLEST_RADIUS {
        return "0 mm".into();
    }
    format!("0, or {} to {} mm", shown(SMALLEST_RADIUS), shown(largest))
}

/// A range between two limits as a message names it; one value when they meet. A range whose
/// low end is above its high end is never shown (`case::tests::no_refusal_shows_an_upside_down_range`).
pub(crate) fn range_text(min: f64, max: f64) -> String {
    debug_assert!(min <= max + 1e-9, "an upside-down range: {min} to {max}");
    if (min - max).abs() < 1e-9 {
        return format!("{} mm", shown(min));
    }
    format!("{} to {} mm", shown(min), shown(max))
}

impl Field {
    /// The range as the field's description ends with it and as a refusal names it.
    pub fn range(&self) -> String {
        if self.key == CORNER_RADIUS.key {
            return radius_range(self.max);
        }
        range_text(self.min, self.max)
    }

    /// The one refusal of a value that is not a number at all (text, a list, a number too large
    /// for a float).
    pub fn not_a_number(&self) -> Refusal {
        Refusal { field: self.key, message: format!("{} must be a number: use {}.", self.title, self.range()) }
    }

    /// A refusal of this field's value in the common form: title, value, what is wrong, the
    /// range that would do.
    pub(crate) fn refuse(&self, value: f64, wrong: &str, range: &str) -> Refusal {
        Refusal { field: self.key, message: format!("{} {} mm is {wrong}: use {range}.", self.title, shown(value)) }
    }

    /// Refuses a value outside the range, or one that is not a number.
    pub fn check(&self, value: f64) -> Result<(), Refusal> {
        if !value.is_finite() {
            return Err(self.not_a_number());
        }
        if value < self.min {
            return Err(self.refuse(value, "too small", &self.range()));
        }
        if value > self.max {
            return Err(self.refuse(value, "too large", &self.range()));
        }
        Ok(())
    }
}

/// Parameters that are not an object of fields (a list, a text): refused, since read as "nothing
/// given" they would build the default case.
pub fn not_an_object(entry: &str) -> Refusal {
    Refusal { field: "params", message: format!("{entry} takes its values as an object of fields, such as {{\"wall\": 2}}.") }
}

/// A choice given that is not offered (a long text cut to 20 characters, the message being for a
/// dialog), naming what is: "use M2, M2.5 or M3." with `or_last`, else "use a, b, c.".
pub fn not_offered(key: &'static str, title: &str, given: &str, offered: &[&str], or_last: bool) -> Refusal {
    let given: String = given.chars().take(20).collect();
    let list = match offered.split_last() {
        Some((last, rest)) if or_last && !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => offered.join(", "),
    };
    Refusal { field: key, message: format!("{title} {given} is not offered: use {list}.") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_knows_its_place() {
        for (index, field) in FIELDS.iter().enumerate() {
            assert_eq!(field.index, index, "{}", field.key);
            assert!(field.min <= field.default && field.default <= field.max, "{}", field.key);
        }
        let mut keys: Vec<&str> = FIELDS.iter().map(|f| f.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), FIELDS.len(), "a key is used twice");
    }

    #[test]
    fn the_defaults_are_the_brief_s() {
        let defaults: Vec<(&str, f64)> = FIELDS.iter().map(|f| (f.key, f.default)).collect();
        assert_eq!(
            defaults,
            [
                ("board_length", 85.0),
                ("board_width", 56.0),
                ("board_thickness", 1.6),
                ("hole_spacing_along", 58.0),
                ("hole_spacing_across", 49.0),
                ("hole_offset_along", 3.5),
                ("hole_offset_across", 3.5),
                ("hole_diameter", 3.2),
                ("overhang", 0.0),
                ("standoff_height", 5.0),
                ("room_above", 16.0),
                ("addon_spacing", 8.0),
                ("addon_height", 5.0),
                ("clearance", 1.0),
                ("wall", 2.0),
                ("floor", 2.0),
                ("top", 2.0),
                ("corner_radius", 3.0),
                ("joint_gap", 0.2),
                ("pos_x", 0.0),
                ("pos_y", 0.0),
                ("extra_front", 0.0),
                ("extra_back", 0.0),
                ("extra_left", 0.0),
                ("extra_right", 0.0),
                ("extra_above", 0.0),
            ]
        );
    }

    #[test]
    fn a_range_reads_as_the_description_ends() {
        assert_eq!(WALL.range(), "1.7 to 10 mm");
        assert_eq!(ROOM_ABOVE.range(), "5 to 300 mm");
        assert_eq!(CORNER_RADIUS.range(), "0, or 0.1 to 50 mm");
        assert_eq!(POS_X.range(), "-10000 to 10000 mm");
    }

    #[test]
    fn a_value_out_of_range_names_title_value_and_range() {
        assert_eq!(WALL.check(1.7), Ok(()));
        assert_eq!(WALL.check(10.0), Ok(()));
        assert_eq!(WALL.check(0.3).unwrap_err().message, "Wall 0.3 mm is too small: use 1.7 to 10 mm.");
        assert_eq!(WALL.check(10.01).unwrap_err().message, "Wall 10.01 mm is too large: use 1.7 to 10 mm.");
        assert_eq!(BOARD_LENGTH.check(1e308).unwrap_err().message, "Board length 1e308 mm is too large: use 10 to 400 mm.");
    }

    #[test]
    fn a_value_that_is_no_number_is_refused_in_one_way() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(FLOOR.check(value), Err(FLOOR.not_a_number()));
        }
        assert_eq!(FLOOR.not_a_number().message, "Floor must be a number: use 0.8 to 10 mm.");
    }
}
