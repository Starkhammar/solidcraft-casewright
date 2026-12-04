//! The plugin's entries, as SolidCraft calls them by name.

use crate::build;
use crate::host::{Host, HostError};
use crate::params::read_body;
use crate::store::Store;
use case_math::Refusal;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum EntryError {
    /// The plugin's own refusal, decided before any command ran.
    Refused(Refusal),
    Host(HostError),
}

impl From<HostError> for EntryError {
    fn from(e: HostError) -> Self {
        EntryError::Host(e)
    }
}

impl From<Refusal> for EntryError {
    fn from(e: Refusal) -> Self {
        EntryError::Refused(e)
    }
}

pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, EntryError> {
    match entry {
        "create" => create(host, params),
        other => Err(EntryError::Refused(Refusal { field: "entry", message: format!("Casewright has no entry `{other}`.") })),
    }
}

/// A size for a reply: free of the last digits of float noise (59.6, not 59.599999999999994).
fn tidy(value: f64) -> f64 {
    (value * 1e6).round() / 1e6
}

/// Create Case: one body, `<id> Body`. Everything that can be refused is refused before the
/// first host call, since a command SolidCraft refuses ends the run and cannot be caught.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let spec = read_body(raw)?;
    spec.check()?;
    let mut store = Store::load(host)?;
    let id = store.new_id();
    build::body(host, &id, &spec)?;
    store.save(host)?;
    Ok(json!({
        "case": id,
        "body": build::body_name(&id),
        "outside": {"length": tidy(spec.outside_length()), "width": tidy(spec.outside_width()), "height": tidy(spec.outside_height())}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    #[test]
    fn create_replies_with_the_id_and_the_outside_size() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({})).unwrap();
        assert_eq!(reply, json!({"case": "c1", "body": "c1 Body", "outside": {"length": 91.0, "width": 62.0, "height": 35.0}}));
        assert_eq!(host.commands(), ["storage.get", "solid.box", "solid.fillet", "solid.shell", "storage.set"]);
        assert_eq!(host.document, json!({"next_id": 2}));
    }

    #[test]
    fn the_second_case_is_c2() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        let reply = execute(&mut host, "create", &json!({"corner_radius": 0})).unwrap();
        assert_eq!((&reply["case"], &reply["body"]), (&json!("c2"), &json!("c2 Body")));
        assert_eq!(host.calls.iter().filter(|(c, p)| c == "solid.box" && p["body_name"] == "c2 Body").count(), 1);
        assert_eq!(host.document, json!({"next_id": 3}));
    }

    #[test]
    fn the_outside_size_is_free_of_float_noise() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"wall": 0.8})).unwrap();
        assert_eq!(reply["outside"], json!({"length": 88.6, "width": 59.6, "height": 35.0}));
    }

    #[test]
    fn a_refusal_makes_no_host_call() {
        for (params, message) in [
            (json!({"wall": 0.3}), "Wall 0.3 mm is too small: use 0.8 to 10 mm."),
            (json!({"corner_radius": 40}), "Outside corner radius 40 mm is too large for the 62 mm outside width: use 0 to 31 mm."),
            (json!({"floor": "thick"}), "Floor must be a number: use 0.8 to 10 mm."),
        ] {
            let mut host = FakeHost::default();
            match execute(&mut host, "create", &params) {
                Err(EntryError::Refused(refusal)) => assert_eq!(refusal.message, message),
                other => panic!("{params}: {other:?}"),
            }
            assert!(host.calls.is_empty(), "{params}: {:?}", host.commands());
        }
    }

    #[test]
    fn data_that_cannot_be_read_stops_the_run_before_it_builds() {
        let mut host = FakeHost { document: json!({"next_id": "many"}), ..FakeHost::default() };
        assert!(matches!(execute(&mut host, "create", &json!({})), Err(EntryError::Host(_))));
        assert_eq!(host.commands(), ["storage.get"]);
    }

    #[test]
    fn an_unknown_entry_is_refused() {
        let mut host = FakeHost::default();
        assert!(matches!(execute(&mut host, "polish", &json!({})), Err(EntryError::Refused(_))));
        assert!(host.calls.is_empty());
    }

    /// The heaviest run so far (own floor, round corners) against the 256 host calls a run may
    /// make and the 200 the project keeps to.
    #[test]
    fn the_heaviest_create_takes_six_host_calls() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"floor": 3})).unwrap();
        assert_eq!(host.calls.len(), 6);
    }
}
