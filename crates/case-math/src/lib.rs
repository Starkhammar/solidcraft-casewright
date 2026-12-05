//! The rules of a Casewright case, without SolidCraft: the fields of Create Case with their
//! ranges, every size that follows from them, and every refusal with its message.
//!
//! A command SolidCraft refuses ends a plugin's run and cannot be caught, so every refusal is
//! decided here, before the first build command. SolidCraft itself refuses almost nothing that
//! cannot be printed, so most limits are the plugin's own; each says in a comment which build on
//! SolidCraft 0.54.1 (`solidcraft-cli`, headless) showed it, or that it is a printing rule, and
//! is tied to a test.

pub mod budget;
pub mod case;
pub mod catalogue;
pub mod field;
pub mod layout;
pub mod opening;
pub mod place;
#[cfg(test)]
mod proptests;
pub mod screw;
pub mod screws;

pub use case::{CaseSpec, Fix, Hold, HoleKind, HoleList, Layout, Rect};
pub use field::{Field, FIELDS};
pub use opening::{Opening, Shape, Wall};
pub use screw::{Screw, ScrewSizes};

/// A value the plugin does not build: the field it belongs to and the whole message for the
/// person, in the form `Wall 0.3 mm is too small: use 1.7 to 10 mm.`
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub field: &'static str,
    pub message: String,
}

/// The step every length is rounded to before anything else: 0.01 mm. Finer is noise for a part
/// printed with a 0.4 mm nozzle, and SolidCraft refuses some shapes a hair off another (a radius
/// 0.000001 to 0.0002 above the wall failed in solid.shell or solid.offset_face (which the build used
/// until 2026-12-05), as did a floor
/// a hair off the wall); a hundredth off builds (plugin cases `hundredths-*`).
pub const STEP: f64 = 0.01;

/// A length in hundredths of a millimetre, the unit the rules compare in, so that no comparison
/// hangs on the last digit of a float.
pub(crate) fn hundredths(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

/// A length rounded to the step. A number too large to round is left as it is (its range
/// refuses it).
pub fn rounded(value: f64) -> f64 {
    if value.is_finite() && value.abs() < 1e9 {
        hundredths(value) as f64 / 100.0
    } else {
        value
    }
}

/// A limit rounded up to the step: the smallest value on the step that is at least the limit.
pub(crate) fn step_up(limit: f64) -> f64 {
    ((limit * 100.0) - 1e-7).ceil() / 100.0
}

/// A limit rounded down to the step: the largest value on the step that is at most the limit.
pub(crate) fn step_down(limit: f64) -> f64 {
    ((limit * 100.0) + 1e-7).floor() / 100.0
}

/// A value in a message: at most two decimals (values are rounded to the step before they are
/// checked); a number beyond any size a case could have in powers of ten (1e308, not 309 digits).
pub fn shown(value: f64) -> String {
    if value.abs() >= 1e9 {
        format!("{value:e}")
    } else {
        // rounding again takes off the float noise of a sum (59.62, not 59.620000000000005);
        // adding 0 turns -0 into 0
        format!("{}", (value * 100.0).round() / 100.0 + 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_round_to_a_hundredth() {
        assert_eq!(rounded(2.004999), 2.0);
        assert_eq!(rounded(59.616), 59.62);
        assert_eq!(rounded(2.0002), 2.0);
        assert_eq!(rounded(0.7999999999999999), 0.8);
        assert_eq!(rounded(1e-320), 0.0);
        // too large to round: left for the range to refuse
        assert_eq!(rounded(1e308), 1e308);
        assert!(rounded(f64::NAN).is_nan());
    }

    #[test]
    fn limits_round_towards_what_is_allowed() {
        assert_eq!(step_up(1.95), 1.95);
        assert_eq!(step_up(1.951), 1.96);
        assert_eq!(step_down(31.005), 31.0);
        assert_eq!(step_down(8.4), 8.4);
        assert_eq!(step_up(0.1 + 0.2), 0.3);
    }

    #[test]
    fn values_are_shown_short() {
        assert_eq!(shown(59.620000000000005), "59.62");
        assert_eq!(shown(87.0), "87");
        assert_eq!(shown(-0.004), "0");
        assert_eq!(shown(1e308), "1e308");
        assert_eq!(shown(-1e308), "-1e308");
        assert_eq!(shown(123456789012345678901234567890.0), "1.2345678901234568e29");
    }
}
