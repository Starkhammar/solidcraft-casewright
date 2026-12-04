//! Casewright's data in the design (`storage.get` / `storage.set`): the counter the case ids
//! come from, and each case's specification under its id.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::{case_params, read_case};
use case_math::place::Footprint;
use case_math::CaseSpec;
use serde_json::{json, Map, Value};

/// The format this version writes: the manifest's `runtime.data_format`.
pub const DATA_FORMAT: u64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    /// The number the next case's id takes: c1 for the first case of a design.
    pub next_id: u64,
    /// The whole document as it was read, so that what this version does not know is written
    /// back as it was. Its `cases` holds a record a case, by id.
    document: Map<String, Value>,
}

/// What is kept of a case: its specification as Create Case's parameters (with the place it was
/// built at), and the names SolidCraft gave what was built.
pub struct Record<'a> {
    pub spec: &'a CaseSpec,
    pub component: &'a str,
    pub base: &'a str,
    pub cover: &'a str,
}

fn failed(message: String) -> HostError {
    HostError { kind: HostErrorKind::CommandFailed, message }
}

impl Store {
    /// Reads the data from the design; a design without any starts at c1. Data saved by a newer
    /// version of the plugin is refused, as is data that cannot be read: counting on from a
    /// guess could give two cases one id.
    pub fn load(host: &mut dyn Host) -> Result<Store, HostError> {
        let reply = host.run("storage.get", json!({}))?;
        if let (Some(data), Some(plugin)) = (reply["format"].as_u64(), reply["plugin_format"].as_u64()) {
            if data > plugin {
                return Err(failed(format!(
                    "the cases in this design were saved by a newer version of Casewright (data format {data}, this version reads {plugin}): update the plugin"
                )));
            }
        }
        let unreadable = |why: &str| failed(format!("Casewright's data in this design cannot be read: {why}"));
        match &reply["document"] {
            Value::Null => Ok(Store { next_id: 1, document: Map::new() }),
            Value::Object(document) => {
                if !matches!(document.get("cases"), None | Some(Value::Object(_))) {
                    return Err(unreadable("`cases` is not an object"));
                }
                match document.get("next_id").and_then(Value::as_u64) {
                    Some(next_id) if next_id >= 1 => Ok(Store { next_id, document: document.clone() }),
                    _ => Err(unreadable("`next_id` is not a whole number from 1 up")),
                }
            }
            _ => Err(unreadable("it is not a JSON object")),
        }
    }

    fn cases(&self) -> Option<&Map<String, Value>> {
        self.document.get("cases").and_then(Value::as_object)
    }

    /// True when a case is stored under this id.
    pub fn holds(&self, id: &str) -> bool {
        self.cases().is_some_and(|cases| cases.contains_key(id))
    }

    /// The id of a new case: c1, c2 ... An id is never given twice in a design, also after a
    /// case was deleted.
    pub fn new_id(&mut self) -> String {
        let id = format!("c{}", self.next_id);
        self.next_id += 1;
        id
    }

    /// Where the stored cases stand, by id. A record this version cannot read is passed over.
    pub fn footprints(&self) -> Vec<(String, Footprint)> {
        let Some(cases) = self.cases() else { return Vec::new() };
        cases.iter().filter_map(|(id, record)| Some((id.clone(), read_case(record.get("spec")?).ok()?.footprint()))).collect()
    }

    pub fn insert(&mut self, id: &str, record: &Record) {
        let spec = record.spec;
        let value = json!({
            "spec": case_params(spec),
            "component": record.component,
            "base": record.base,
            "cover": record.cover,
        });
        let cases = self.document.entry("cases").or_insert_with(|| json!({}));
        cases.as_object_mut().expect("load refuses any other `cases`").insert(id.into(), value);
    }

    pub fn save(&self, host: &mut dyn Host) -> Result<(), HostError> {
        let mut document = self.document.clone();
        document.insert("next_id".into(), json!(self.next_id));
        host.run("storage.set", json!({"document": document}))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;
    use case_math::field::POS_X;

    fn record(spec: &CaseSpec) -> Record<'_> {
        Record { spec, component: "c1 Case 91 x 62 x 26.6", base: "c1 Base", cover: "c1 Cover" }
    }

    #[test]
    fn a_design_without_data_starts_at_c1() {
        let mut host = FakeHost::default();
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!((store.new_id().as_str(), store.new_id().as_str()), ("c1", "c2"));
        store.save(&mut host).unwrap();
        assert_eq!(host.document, json!({"next_id": 3}));
        assert_eq!(Store::load(&mut host).unwrap().new_id(), "c3");
    }

    #[test]
    fn a_case_is_stored_whole_under_its_id() {
        let mut host = FakeHost::default();
        let mut store = Store::load(&mut host).unwrap();
        let id = store.new_id();
        let spec = CaseSpec::default().with(&POS_X, 101.0);
        store.insert(&id, &record(&spec));
        store.save(&mut host).unwrap();
        let stored = &host.document["cases"]["c1"];
        assert_eq!(stored["spec"], case_params(&spec));
        assert_eq!(stored["spec"]["pos_x"], 101.0);
        assert_eq!(
            (&stored["component"], &stored["base"], &stored["cover"]),
            (&json!("c1 Case 91 x 62 x 26.6"), &json!("c1 Base"), &json!("c1 Cover"))
        );
        // and reads back: the case's whole specification, and where it stands
        let back = Store::load(&mut host).unwrap();
        assert!(back.holds("c1") && !back.holds("c2"));
        assert_eq!(read_case(&host.document["cases"]["c1"]["spec"]), Ok(spec));
        assert_eq!(back.footprints(), [("c1".to_string(), Footprint { x0: 101.0, y0: 0.0, x1: 192.0, y1: 62.0 })]);
    }

    #[test]
    fn what_this_version_does_not_know_is_kept() {
        let document = json!({"next_id": 4, "cases": {"c1": {"spec": {"lid": "snaps"}, "openings": [1]}, "c2": "?"}, "settings": {"a": 1}});
        let mut host = FakeHost { document: document.clone(), ..FakeHost::default() };
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!(store.new_id(), "c4");
        // a record that cannot be read as a case has no place
        assert_eq!(store.footprints().len(), 1);
        store.save(&mut host).unwrap();
        let mut expected = document;
        expected["next_id"] = json!(5);
        assert_eq!(host.document, expected);
    }

    #[test]
    fn data_from_a_newer_version_is_refused() {
        let mut host = FakeHost { document: json!({"next_id": 2}), saved_format: Some(2), ..FakeHost::default() };
        let error = Store::load(&mut host).unwrap_err();
        assert!(error.message.contains("newer version of Casewright (data format 2, this version reads 1)"), "{}", error.message);
    }

    #[test]
    fn data_that_cannot_be_read_is_refused() {
        for document in [
            json!([1]),
            json!({}),
            json!({"next_id": 0}),
            json!({"next_id": "2"}),
            json!({"next_id": 1.5}),
            json!({"next_id": 2, "cases": []}),
        ] {
            let mut host = FakeHost { document: document.clone(), ..FakeHost::default() };
            let error = Store::load(&mut host).unwrap_err();
            assert!(error.message.starts_with("Casewright's data in this design cannot be read"), "{document}: {}", error.message);
        }
    }
}
