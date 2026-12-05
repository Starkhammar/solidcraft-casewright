//! Casewright's data in the design (`storage.get` / `storage.set`): the counter the case ids
//! come from, and each case's specification under its id.

use crate::host::{Host, HostError, HostErrorKind};
use crate::params::{case_params, opening_json, read_case, stored_opening};
use case_math::place::Footprint;
use case_math::{CaseSpec, Opening, ScrewSizes};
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

/// What is kept of a case: its specification as Create Case's parameters (with the place it
/// was built at), its openings, and the names of what was built: the component (with its id),
/// the two bodies and every feature, so that a rebuild removes exactly what the plugin made.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredCase {
    pub spec: CaseSpec,
    pub openings: Vec<Opening>,
    /// The number the next opening of this case takes; a number is never given twice.
    pub next_opening: u32,
    pub component: String,
    pub component_id: Option<u64>,
    pub base: String,
    pub cover: String,
    pub features: Vec<String>,
}

fn failed(message: String) -> HostError {
    HostError { kind: HostErrorKind::CommandFailed, message }
}

impl Store {
    /// Reads the data from the design; a design without any starts at c1. Data saved by a newer
    /// version of the plugin is refused, as is data that cannot be read: counting on from a
    /// guess could give two cases one id.
    pub fn load(host: &mut dyn Host) -> Result<Store, HostError> {
        Store::read(&host.run("storage.get", json!({}))?)
    }

    /// The data in a `storage.get` reply.
    pub fn read(reply: &Value) -> Result<Store, HostError> {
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
        cases
            .iter()
            .filter_map(|(id, record)| {
                let spec = read_case(record.get("spec")?).ok()?;
                // as built: with the corner columns and growth its openings gave it
                let openings: Vec<Opening> =
                    record.get("openings").and_then(Value::as_array).map(|l| l.iter().filter_map(stored_opening).collect()).unwrap_or_default();
                let spec = spec.arranged(&openings).unwrap_or(spec);
                Some((id.clone(), spec.footprint()))
            })
            .collect()
    }

    /// The ids of the stored cases, in the order they were made.
    pub fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.cases().map(|cases| cases.keys().cloned().collect()).unwrap_or_default();
        ids.sort_by_key(|id| (id.trim_start_matches('c').parse::<u64>().unwrap_or(u64::MAX), id.clone()));
        ids
    }

    /// The case stored under an id: none when there is none, an error saying why when the
    /// record cannot be read.
    pub fn case(&self, id: &str) -> Result<Option<StoredCase>, String> {
        let Some(record) = self.cases().and_then(|cases| cases.get(id)) else { return Ok(None) };
        let unreadable = |what: &str| format!("the saved data of case {id} cannot be read ({what})");
        let mut spec = read_case(record.get("spec").unwrap_or(&Value::Null)).map_err(|_| unreadable("its specification"))?;
        // the screw's sizes it was built with; a case stored before they were kept was built
        // with the sizes of then
        let sizes = match record.get("screw_sizes") {
            None => spec.screw.sizes_before_2026_12_05(),
            Some(sizes) => {
                let size = |key: &str| sizes.get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0);
                (|| {
                    Some(ScrewSizes {
                        clearance: size("clearance")?,
                        pilot: size("pilot")?,
                        countersink: size("countersink")?,
                        standoff: size("standoff")?,
                        column: size("column")?,
                    })
                })()
                .ok_or_else(|| unreadable("its screw sizes"))?
            }
        };
        spec.sizes = (sizes != spec.screw.sizes()).then_some(sizes);
        let text = |key: &str| record.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| unreadable(key));
        let openings: Vec<Opening> = match record.get("openings") {
            None => Vec::new(),
            Some(list) => list
                .as_array()
                .and_then(|items| items.iter().map(stored_opening).collect::<Option<Vec<_>>>())
                .ok_or_else(|| unreadable("its openings"))?,
        };
        // laid out as it was built: the corner columns, growth and pressers its openings gave it
        if let Ok(laid) = spec.arranged(&openings) {
            spec = laid;
        }
        let after_last = openings.iter().map(|o| o.number + 1).max().unwrap_or(1);
        let next_opening = record.get("next_opening").and_then(Value::as_u64).map_or(after_last, |n| (n as u32).max(after_last));
        let features = match record.get("features") {
            None => Vec::new(),
            Some(list) => list
                .as_array()
                .and_then(|items| items.iter().map(|f| f.as_str().map(str::to_string)).collect::<Option<Vec<_>>>())
                .ok_or_else(|| unreadable("its features"))?,
        };
        Ok(Some(StoredCase {
            spec,
            openings,
            next_opening,
            component: text("component")?,
            component_id: record.get("component_id").and_then(Value::as_u64),
            base: text("base")?,
            cover: text("cover")?,
            features,
        }))
    }

    /// Forgets the cases `gone` says are no longer in the design (the person deleted them), so
    /// that they hold no place any more; their ids are not given out again. A record this
    /// version cannot read is kept. Gives the ids forgotten.
    pub fn prune(&mut self, gone: impl Fn(&StoredCase) -> bool) -> Vec<String> {
        let forgotten: Vec<String> = self.ids().into_iter().filter(|id| matches!(self.case(id), Ok(Some(case)) if gone(&case))).collect();
        if let Some(cases) = self.document.get_mut("cases").and_then(Value::as_object_mut) {
            for id in &forgotten {
                cases.remove(id);
            }
        }
        forgotten
    }

    /// Stores a case under its id; what another version kept in the record stays.
    pub fn put(&mut self, id: &str, case: &StoredCase) {
        let cases = self.document.entry("cases").or_insert_with(|| json!({}));
        let cases = cases.as_object_mut().expect("load refuses any other `cases`");
        let record = cases.entry(id.to_string()).or_insert_with(|| json!({}));
        if !record.is_object() {
            *record = json!({});
        }
        record["spec"] = case_params(&case.spec);
        let sizes = case.spec.screw_sizes();
        record["screw_sizes"] = json!({
            "clearance": sizes.clearance, "pilot": sizes.pilot, "countersink": sizes.countersink, "standoff": sizes.standoff, "column": sizes.column
        });
        record["openings"] = case.openings.iter().map(opening_json).collect();
        record["next_opening"] = json!(case.next_opening);
        record["component"] = json!(case.component);
        record["component_id"] = json!(case.component_id);
        record["base"] = json!(case.base);
        record["cover"] = json!(case.cover);
        record["features"] = json!(case.features);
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
    use case_math::Wall;

    fn stored(spec: CaseSpec) -> StoredCase {
        StoredCase {
            spec,
            openings: Vec::new(),
            next_opening: 1,
            component: "c1 Case 91 x 62 x 26.6".into(),
            component_id: Some(1),
            base: "c1 Base".into(),
            cover: "c1 Cover".into(),
            features: vec!["c1 Base Block".into(), "c1 Cover Block".into()],
        }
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
        let opening = Opening { number: 4, wall: Wall::Left, ..Opening::default() }.settled().unwrap();
        let case = StoredCase { openings: vec![opening], next_opening: 7, ..stored(spec) };
        store.put(&id, &case);
        store.save(&mut host).unwrap();
        let record = &host.document["cases"]["c1"];
        assert_eq!(record["spec"], case_params(&spec));
        assert_eq!(record["spec"]["pos_x"], 101.0);
        assert_eq!(record["openings"], json!([opening_json(&opening)]));
        assert_eq!((&record["next_opening"], &record["component_id"]), (&json!(7), &json!(1)));
        assert_eq!(
            (&record["component"], &record["base"], &record["cover"]),
            (&json!("c1 Case 91 x 62 x 26.6"), &json!("c1 Base"), &json!("c1 Cover"))
        );
        assert_eq!(record["features"], json!(["c1 Base Block", "c1 Cover Block"]));
        // and reads back whole
        let back = Store::load(&mut host).unwrap();
        assert!(back.holds("c1") && !back.holds("c2"));
        assert_eq!(back.case("c1"), Ok(Some(case)));
        assert_eq!(back.case("c2"), Ok(None));
        assert_eq!(back.footprints(), [("c1".to_string(), Footprint { x0: 101.0, y0: 0.0, x1: 192.0, y1: 62.0 })]);
    }

    /// The review: a change to the screw table would silently change a case built again.
    #[test]
    fn a_case_keeps_the_screw_sizes_it_was_built_with() {
        let record = |sizes: Value| {
            let mut r = json!({"spec": {"board_screw": "M3"}, "component": "K", "base": "c1 Base", "cover": "c1 Cover"});
            if !sizes.is_null() {
                r["screw_sizes"] = sizes;
            }
            r
        };
        let mut host = FakeHost {
            document: json!({"next_id": 4, "cases": {
                "c1": record(Value::Null),
                "c2": record(json!({"clearance": 3.4, "pilot": 2.5, "countersink": 6.5, "standoff": 6.5, "column": 5.9})),
                "c3": record(json!({"clearance": 3.4}))
            }}),
            ..FakeHost::default()
        };
        let mut store = Store::load(&mut host).unwrap();
        // stored before the sizes were kept: the countersink of then
        let old = store.case("c1").unwrap().unwrap();
        assert_eq!(old.spec.screw_sizes().countersink, 6.0);
        assert_eq!(store.case("c2").unwrap().unwrap().spec.screw_sizes().countersink, 6.5);
        assert_eq!(store.case("c3"), Err("the saved data of case c3 cannot be read (its screw sizes)".into()));
        // written back with them
        store.put("c1", &old);
        store.save(&mut host).unwrap();
        assert_eq!(host.document["cases"]["c1"]["screw_sizes"]["countersink"], 6.0);
        // a new case takes the table's
        let new = StoredCase { ..stored(CaseSpec { screw: case_math::Screw::M3, ..CaseSpec::default() }) };
        store.put("c4", &new);
        store.save(&mut host).unwrap();
        assert_eq!(host.document["cases"]["c4"]["screw_sizes"]["countersink"], 6.92);
    }

    #[test]
    fn cases_are_listed_in_the_order_they_were_made() {
        let mut host = FakeHost { document: json!({"next_id": 12, "cases": {"c10": {}, "c2": {}, "c1": {}}}), ..FakeHost::default() };
        assert_eq!(Store::load(&mut host).unwrap().ids(), ["c1", "c2", "c10"]);
    }

    #[test]
    fn a_record_that_cannot_be_read_says_what_is_wrong() {
        let good = json!({"spec": {}, "component": "K", "base": "c1 Base", "cover": "c1 Cover"});
        let mut host = FakeHost {
            document: json!({"next_id": 2, "cases": {"c1": good, "c2": {"spec": {}}, "c3": {"spec": {"wall": "x"}}, "c4": {"spec": {}, "component": "K", "base": "B", "cover": "C", "openings": [{"number": 1}]}}}),
            ..FakeHost::default()
        };
        let store = Store::load(&mut host).unwrap();
        // a record of an earlier version: no openings, no features, no component id
        let old = store.case("c1").unwrap().unwrap();
        assert_eq!((old.openings.len(), old.next_opening, old.component_id, old.features.len()), (0, 1, None, 0));
        assert_eq!(store.case("c2"), Err("the saved data of case c2 cannot be read (component)".into()));
        assert_eq!(store.case("c3"), Err("the saved data of case c3 cannot be read (its specification)".into()));
        assert_eq!(store.case("c4"), Err("the saved data of case c4 cannot be read (its openings)".into()));
    }

    #[test]
    fn an_opening_s_number_is_never_given_twice() {
        let record = json!({"spec": {}, "component": "K", "base": "B", "cover": "C", "next_opening": 2,
            "openings": [{"number": 5, "wall": "Front", "shape": "rectangle", "width": 5, "height": 5, "position": 20, "above": 0, "rounding": 0}]});
        let mut host = FakeHost { document: json!({"next_id": 2, "cases": {"c1": record}}), ..FakeHost::default() };
        assert_eq!(Store::load(&mut host).unwrap().case("c1").unwrap().unwrap().next_opening, 6);
    }

    #[test]
    fn what_this_version_does_not_know_is_kept() {
        let document = json!({"next_id": 4, "cases": {"c1": {"spec": {"lid": "snaps"}, "vents": [1]}, "c2": "?"}, "settings": {"a": 1}});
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
