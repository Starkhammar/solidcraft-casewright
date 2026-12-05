//! The dialog hook: SolidCraft calls it while a dialog is open (and once before an entry run
//! from a script) with the values so far, and takes patches for the fields back. It only reads
//! the plugin's stored data, and replies with no patch for anything it cannot read: an error
//! here would fail a script's whole run.

use crate::entries::find_case;
use crate::params::case_params;
use crate::store::Store;
use serde_json::{json, Map, Value};

/// The patches for an entry's dialog, from the values so far and the reply of `storage.get`.
///
/// Edit Case: every field's default is the chosen case's stored value, so that the dialog opens
/// showing the case as it is, and a value left out keeps what the case has.
/// Add Opening: nothing but the hint. The wall a picked face is on is read by the run itself:
/// the hook knows only the stored data, not where the case's component stands, and SolidCraft
/// takes a default the hook gives as the value of a script's run (a case moved by 30, 20, 5 got
/// its opening in the Top that way, the picked point read as the case's own).
pub fn update_fields(entry: &str, values: &Value, storage: &Value) -> Value {
    let mut reply = Map::new();
    let found = Store::read(storage).ok().and_then(|store| find_case(&store, values).ok());
    if let Some((id, case, _)) = found {
        let spec = &case.spec;
        let size = format!("{} x {} x {} mm", spec.outside_length(), spec.outside_width(), spec.outside_height());
        let openings = match case.openings.len() {
            0 => "no openings".to_string(),
            1 => "1 opening".to_string(),
            n => format!("{n} openings"),
        };
        reply.insert("case".into(), json!({"hint": format!("Case {id}: {size} outside, {openings}.")}));
        if entry == "edit" {
            if let Value::Object(stored) = case_params(spec) {
                for (key, value) in stored {
                    reply.insert(key, json!({"default": value}));
                }
            }
        }
    }
    Value::Object(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{FakeHost, Host};

    fn storage(host: &mut FakeHost) -> Value {
        host.run("storage.get", json!({})).unwrap()
    }

    fn two_cases() -> FakeHost {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        crate::entries::execute(&mut host, "create", &json!({"wall": 3, "board_screw": "M3", "pos_y": 100})).unwrap();
        host
    }

    #[test]
    fn edit_case_opens_with_the_case_s_own_values() {
        let mut host = two_cases();
        let storage = storage(&mut host);
        let reply = update_fields("edit", &json!({"case": "c2"}), &storage);
        assert_eq!(
            (&reply["wall"], &reply["board_screw"], &reply["pos_y"]),
            (&json!({"default": 3.0}), &json!({"default": "M3"}), &json!({"default": 100.0}))
        );
        assert_eq!(reply["case"], json!({"hint": "Case c2: 93 x 64 x 26.6 mm outside, no openings."}));
        // every field of the dialog has its default, and nothing else is patched
        assert_eq!(reply.as_object().unwrap().len(), case_math::FIELDS.len() + 4);
        // by a picked body
        let reply = update_fields("edit", &json!({"body": [{"type": "body", "name": "c1 Cover"}]}), &storage);
        assert_eq!(reply["wall"], json!({"default": 2.0}));
    }

    #[test]
    fn add_opening_leaves_the_wall_of_a_picked_face_to_the_run() {
        let mut host = two_cases();
        let storage = storage(&mut host);
        let face = json!([{"type": "face", "body": "c1 Cover", "index": 3, "point": [91.0, 30.0, 15.0]}]);
        let reply = update_fields("opening", &json!({"face": face}), &storage);
        assert!(reply.get("wall").is_none());
        assert_eq!(reply["case"], json!({"hint": "Case c1: 91 x 62 x 26.6 mm outside, no openings."}));
    }

    #[test]
    fn what_cannot_be_read_gets_no_patch() {
        let mut host = two_cases();
        let good = storage(&mut host);
        // two cases and none chosen; a case that is not there; another entry
        assert_eq!(update_fields("edit", &json!({}), &good), json!({}));
        assert_eq!(update_fields("edit", &json!({"case": "c9"}), &good), json!({}));
        assert_eq!(update_fields("create", &json!({}), &good), json!({}));
        // an entry without fields of its own to fill gets the hint only
        assert_eq!(update_fields("create", &json!({"case": "c1"}), &good).as_object().unwrap().len(), 1);
        // no data, unreadable data, values that are no object
        assert_eq!(update_fields("edit", &json!({}), &json!({"document": null})), json!({}));
        assert_eq!(update_fields("edit", &json!({}), &json!({"document": "?"})), json!({}));
        assert_eq!(update_fields("edit", &json!(null), &json!(null)), json!({}));
    }
}
