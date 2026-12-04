//! Reading Create Case's parameters as the dialog or a script sends them, and writing a case's
//! specification in the same form (which is how it is stored in the design).

use case_math::field::{BOARD_SCREW_KEY, BOARD_SCREW_TITLE};
use case_math::{CaseSpec, Refusal, Screw, FIELDS};
use serde_json::{json, Map, Value};

/// The case asked for: a field left out (or null) takes its default; a value that is not a
/// number is refused, naming the field as the dialog shows it. Keys the plugin does not know
/// are left alone. Parameters that are not an object of fields (a list, a text) are refused:
/// read as "nothing given" they would build the default case.
pub fn read_case(raw: &Value) -> Result<CaseSpec, Refusal> {
    if !raw.is_object() {
        return Err(Refusal {
            field: "params",
            message: "Create Case takes its values as an object of fields, such as {\"wall\": 2}.".into(),
        });
    }
    let mut spec = CaseSpec::default();
    for field in &FIELDS {
        spec.values[field.index] = match raw.get(field.key) {
            None | Some(Value::Null) => field.default,
            // a number too large for a float reads as none, and is refused like any other text
            Some(given) => given.as_f64().ok_or_else(|| field.not_a_number())?,
        };
    }
    spec.screw = match raw.get(BOARD_SCREW_KEY) {
        None | Some(Value::Null) => Screw::DEFAULT,
        Some(given) => given.as_str().and_then(Screw::from_name).ok_or_else(|| {
            let offered: Vec<&str> = Screw::ALL.iter().map(Screw::name).collect();
            let shown = given.as_str().map(str::to_string).unwrap_or_else(|| given.to_string());
            // a long text is cut: the message is for a dialog
            let shown: String = shown.chars().take(20).collect();
            Refusal {
                field: BOARD_SCREW_KEY,
                message: format!("{BOARD_SCREW_TITLE} {shown} is not offered: use {}, {} or {}.", offered[0], offered[1], offered[2]),
            }
        })?,
    };
    Ok(spec)
}

/// A value for a reply or the stored data: free of the last digits of float noise.
pub fn tidy(value: f64) -> f64 {
    (value * 1e6).round() / 1e6 + 0.0
}

/// A case's specification as Create Case's parameters.
pub fn case_params(spec: &CaseSpec) -> Value {
    let mut params = Map::new();
    for field in &FIELDS {
        params.insert(field.key.into(), json!(tidy(spec.value(field))));
    }
    params.insert(BOARD_SCREW_KEY.into(), json!(spec.screw.name()));
    Value::Object(params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use case_math::field::{BOARD_LENGTH, POS_X, WALL};

    #[test]
    fn fields_left_out_take_their_defaults() {
        assert_eq!(read_case(&json!({})), Ok(CaseSpec::default()));
        assert_eq!(read_case(&json!({"wall": null, "board_screw": null})), Ok(CaseSpec::default()));
    }

    #[test]
    fn every_field_is_read_by_its_key() {
        let mut raw = Map::new();
        let mut expected = CaseSpec { screw: Screw::M3, ..CaseSpec::default() };
        for field in &FIELDS {
            let value = field.default + 0.25;
            raw.insert(field.key.into(), json!(value));
            expected.values[field.index] = value;
        }
        raw.insert("board_screw".into(), json!("M3"));
        assert_eq!(read_case(&Value::Object(raw)), Ok(expected));
    }

    #[test]
    fn a_case_reads_back_from_its_own_parameters() {
        let spec = CaseSpec { screw: Screw::M2, ..CaseSpec::default() }.with(&WALL, 2.31).with(&POS_X, -12.5).with(&BOARD_LENGTH, 51.0);
        assert_eq!(read_case(&case_params(&spec)), Ok(spec));
        assert_eq!(case_params(&CaseSpec::default())["board_screw"], "M2.5");
        assert_eq!(case_params(&CaseSpec::default()).as_object().unwrap().len(), FIELDS.len() + 1);
    }

    #[test]
    fn text_in_a_number_field_is_refused() {
        let refusal = read_case(&json!({"wall": "thick"})).unwrap_err();
        assert_eq!(refusal, WALL.not_a_number());
        assert_eq!(refusal.message, "Wall must be a number: use 1.7 to 10 mm.");
        for odd in [json!("2"), json!(true), json!([2]), json!({})] {
            assert_eq!(read_case(&json!({"wall": odd})), Err(WALL.not_a_number()));
        }
    }

    #[test]
    fn a_screw_that_is_not_offered_is_refused() {
        let refusal = read_case(&json!({"board_screw": "M4"})).unwrap_err();
        assert_eq!((refusal.field, refusal.message.as_str()), ("board_screw", "Board screw M4 is not offered: use M2, M2.5 or M3."));
        assert_eq!(read_case(&json!({"board_screw": 3})).unwrap_err().message, "Board screw 3 is not offered: use M2, M2.5 or M3.");
        let long = read_case(&json!({"board_screw": "x".repeat(500)})).unwrap_err().message;
        assert_eq!(long, format!("Board screw {} is not offered: use M2, M2.5 or M3.", "x".repeat(20)));
    }

    #[test]
    fn parameters_that_are_no_object_are_refused() {
        for raw in [json!([1, 2]), json!("x"), json!(3), json!(null), json!(true)] {
            let refusal = read_case(&raw).unwrap_err();
            assert_eq!(refusal.field, "params", "{raw}");
            assert!(refusal.message.starts_with("Create Case takes its values as an object of fields"), "{raw}");
        }
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert_eq!(read_case(&json!({"colour": "red"})), Ok(CaseSpec::default()));
    }

    #[test]
    fn values_for_a_reply_carry_no_float_noise() {
        assert_eq!(tidy(59.620000000000005), 59.62);
        assert_eq!(tidy(-0.0).to_string(), "0");
    }
}
