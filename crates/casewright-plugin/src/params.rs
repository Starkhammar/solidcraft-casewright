//! Reading Create Case's parameters as the dialog or a script sends them.

use case_math::{BodySpec, Refusal, FIELDS};
use serde_json::Value;

/// The body asked for: a field left out (or null) takes its default; a value that is not a
/// number is refused, naming the field as the dialog shows it. Keys the plugin does not know
/// are left alone. Parameters that are not an object of fields (a list, a text) are refused:
/// read as "nothing given" they would build the default case.
pub fn read_body(raw: &Value) -> Result<BodySpec, Refusal> {
    if !raw.is_object() {
        return Err(Refusal { field: "params", message: "Create Case takes its values as an object of fields, such as {\"wall\": 2}.".into() });
    }
    let mut values = [0.0; FIELDS.len()];
    for (value, field) in values.iter_mut().zip(&FIELDS) {
        *value = match raw.get(field.key) {
            None | Some(Value::Null) => field.default,
            // a number too large for a float reads as none, and is refused like any other text
            Some(given) => given.as_f64().ok_or_else(|| field.not_a_number())?,
        };
    }
    let [inside_length, inside_width, inside_height, wall, floor, corner_radius] = values;
    Ok(BodySpec { inside_length, inside_width, inside_height, wall, floor, corner_radius })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fields_left_out_take_their_defaults() {
        assert_eq!(read_body(&json!({})), Ok(BodySpec::default()));
        assert_eq!(read_body(&json!({"wall": null})), Ok(BodySpec::default()));
    }

    #[test]
    fn every_field_is_read_by_its_key() {
        let raw = json!({"inside_length": 100, "inside_width": 60.5, "inside_height": 20, "wall": 1.2, "floor": 1.6, "corner_radius": 0});
        let spec = BodySpec { inside_length: 100.0, inside_width: 60.5, inside_height: 20.0, wall: 1.2, floor: 1.6, corner_radius: 0.0 };
        assert_eq!(read_body(&raw), Ok(spec));
    }

    #[test]
    fn text_in_a_number_field_is_refused() {
        let refusal = read_body(&json!({"wall": "thick"})).unwrap_err();
        assert_eq!((refusal.field, refusal.message.as_str()), ("wall", "Wall must be a number: use 0.8 to 10 mm."));
    }

    #[test]
    fn parameters_that_are_no_object_are_refused() {
        for raw in [json!([1, 2]), json!("x"), json!(3), json!(null), json!(true)] {
            let refusal = read_body(&raw).unwrap_err();
            assert_eq!(refusal.field, "params", "{raw}");
            assert!(refusal.message.starts_with("Create Case takes its values as an object of fields"), "{raw}");
        }
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert_eq!(read_body(&json!({"colour": "red"})), Ok(BodySpec::default()));
    }
}
