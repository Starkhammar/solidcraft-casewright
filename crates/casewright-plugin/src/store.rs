//! Casewright's data in the design (`storage.get` / `storage.set`): for now the counter the case
//! ids come from.

use crate::host::{Host, HostError, HostErrorKind};
use serde_json::{json, Map, Value};

/// The format this version writes: the manifest's `runtime.data_format`.
pub const DATA_FORMAT: u64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    /// The number the next case's id takes: c1 for the first case of a design.
    pub next_id: u64,
    /// The whole document as it was read, so that keys this version does not know are written
    /// back as they were.
    document: Map<String, Value>,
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
            Value::Object(document) => match document.get("next_id").and_then(Value::as_u64) {
                Some(next_id) if next_id >= 1 => Ok(Store { next_id, document: document.clone() }),
                _ => Err(unreadable("`next_id` is not a whole number from 1 up")),
            },
            _ => Err(unreadable("it is not a JSON object")),
        }
    }

    /// The id of a new case: c1, c2 ... An id is never given twice in a design, also after a
    /// case was deleted.
    pub fn new_id(&mut self) -> String {
        let id = format!("c{}", self.next_id);
        self.next_id += 1;
        id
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
    fn keys_this_version_does_not_know_are_kept() {
        let mut host = FakeHost { document: json!({"next_id": 4, "cases": {"c1": {"lid": "screws"}}}), ..FakeHost::default() };
        let mut store = Store::load(&mut host).unwrap();
        assert_eq!(store.new_id(), "c4");
        store.save(&mut host).unwrap();
        assert_eq!(host.document, json!({"next_id": 5, "cases": {"c1": {"lid": "screws"}}}));
    }

    #[test]
    fn data_from_a_newer_version_is_refused() {
        let mut host = FakeHost { document: json!({"next_id": 2}), saved_format: Some(2), ..FakeHost::default() };
        let error = Store::load(&mut host).unwrap_err();
        assert!(error.message.contains("newer version of Casewright (data format 2, this version reads 1)"), "{}", error.message);
    }

    #[test]
    fn data_that_cannot_be_read_is_refused() {
        for document in [json!([1]), json!({}), json!({"next_id": 0}), json!({"next_id": "2"}), json!({"next_id": 1.5})] {
            let mut host = FakeHost { document: document.clone(), ..FakeHost::default() };
            let error = Store::load(&mut host).unwrap_err();
            assert!(error.message.starts_with("Casewright's data in this design cannot be read"), "{document}: {}", error.message);
        }
    }
}
