//! The Manual entry: Run draws the chosen topic's page in the design itself, square on to the
//! reader, beside the cases, and records it ([`shown`]); the next manual run replaces it, and
//! "Close the manual" removes it. A preview draws the same page. Made as Gearwright's manual is.

pub mod draw;
pub mod page;
pub mod render;
pub mod shown;
pub mod topics;

use serde_json::{json, Value};

use crate::entries::EntryError;
use crate::host::{Host, HostError};
use crate::store::Store;
use case_math::Refusal;

pub const DEFAULT_TOPIC: &str = "start_here";
/// The Topic option that removes the page and draws none; it is not a page.
pub const CLOSE: &str = "close";
pub const CLOSE_TITLE: &str = "Close the manual";
/// The page is placed this far clear of the cases, mm.
pub const MARGIN: f64 = 20.0;
/// What "Close the manual" says when the design holds no record of a page.
pub const NO_PAGE_RECORDED: &str = "No manual page is recorded in this design, so nothing was removed. A page left from elsewhere is removed by deleting its sketches by hand: Manual Picture, Manual Text, Manual Text 2 and so on.";

fn refuse(message: String) -> EntryError {
    EntryError::Refused(Refusal { field: "topic", message })
}

/// A host that counts the calls made through it.
struct Counted<'a> {
    host: &'a mut dyn Host,
    calls: usize,
}

impl Host for Counted<'_> {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        self.calls += 1;
        self.host.run(command, params)
    }
}

/// How far to move the page (world x, y) so that it stands [`MARGIN`] clear of every case:
/// nothing when it already is; otherwise beside the cases' box on the side with the shortest move.
pub fn page_offset(page: [[f64; 2]; 2], cases: &[case_math::place::Footprint]) -> [f64; 2] {
    let Some(u) = cases.iter().copied().reduce(|a, b| case_math::place::Footprint {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    }) else {
        return [0.0, 0.0];
    };
    let (min, max) = (page[0], page[1]);
    let clear = min[0] - MARGIN >= u.x1 || max[0] + MARGIN <= u.x0 || min[1] - MARGIN >= u.y1 || max[1] + MARGIN <= u.y0;
    if clear {
        return [0.0, 0.0];
    }
    let candidates = [[u.x1 + MARGIN - min[0], 0.0], [u.x0 - MARGIN - max[0], 0.0], [0.0, u.y1 + MARGIN - min[1]], [0.0, u.y0 - MARGIN - max[1]]];
    candidates.into_iter().min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).expect("four candidates")
}

/// Reads `topic` (refused, naming Topic, when it is neither a topic nor `close`, before any host
/// call) and lays its page out. Then `storage.get`, read as every entry reads it; `component.list`
/// and `document.inspect`. The page already in the design is removed by its record; one the
/// person built on is refused, naming the feature, before anything changes. For a topic: the
/// page is drawn in the design itself (the active component is made active again afterwards),
/// clear of the cases, under the first free series of names; the record is written into the
/// document as read and the camera turned onto the page: {"topic", "shown": true, "host_calls"}.
/// For `close`: the record is taken out of the document (none is written when there was none,
/// and a document that held nothing else goes back to none) and Home is asked for.
pub fn manual(host: &mut dyn Host, params: &Value) -> Result<Value, EntryError> {
    let topic = match params.get("topic") {
        None | Some(Value::Null) => topics::find(DEFAULT_TOPIC),
        Some(Value::String(id)) if id == CLOSE => None,
        Some(Value::String(id)) => Some(topics::find(id).ok_or_else(|| refuse(format!("Topic {id} is not in the manual: choose one of the list.")))?),
        Some(other) => return Err(refuse(format!("Topic must be a topic's name, not {other}."))),
    };
    let items = topic.map(|t| {
        let page = (t.page)();
        let see_also: Vec<&str> = page.see_also.iter().map(|id| topics::find(id).map_or(*id, |t| t.title)).collect();
        page::layout(t.title, &page, &see_also)
    });
    let mut host = Counted { host, calls: 0 };
    let stored = host.run("storage.get", json!({}))?;
    let store = Store::read(&stored)?;
    if stored["read_only"] == true {
        return Err(refuse("The Casewright data in this design is read-only, so the manual cannot record its page here.".into()));
    }
    let mut document = stored["document"].clone();
    let list = host.run("component.list", json!({}))?;
    let held = shown::Inspected::read(&mut host)?;
    let record = document.get(shown::RECORD_KEY).cloned();
    let removal = shown::remove(&mut host, record.as_ref(), &held)?;
    if removal.kept() {
        return Err(refuse(format!(
            "The manual's page cannot be replaced or removed: {}; delete that or build it on a sketch of your own, then run the manual again.",
            removal.why()
        )));
    }
    let had_record = document.as_object_mut().and_then(|d| d.remove(shown::RECORD_KEY)).is_some();
    let (Some(topic), Some(items)) = (topic, items) else {
        if had_record {
            // nothing but the counter a page put there: the design goes back to no data
            let bare = document.as_object().is_some_and(|d| d.len() == 1 && d.get("next_id") == Some(&json!(1)));
            host.run("storage.set", json!({"document": if bare { Value::Null } else { document }}))?;
        }
        host.run("view.home", json!({}))?;
        let mut reply = json!({"topic": CLOSE, "shown": false, "removed": removal.removed, "host_calls": host.calls});
        if !shown::recorded(record.as_ref()) {
            reply["message"] = json!(NO_PAGE_RECORDED);
        }
        return Ok(reply);
    };
    let gone: Vec<String> = if removal.removed { shown::page_sketches(record.as_ref(), &held).into_iter().map(|s| s.name).collect() } else { Vec::new() };
    let taken: Vec<String> = held.names().into_iter().filter(|n| !gone.contains(n)).collect();
    let names = shown::PageNames::free(&taken, render::sketch_count(&items));
    let cases: Vec<case_math::place::Footprint> = store.footprints().into_iter().map(|(_, f)| f).collect();
    let by = page_offset([page::PAGE.min, page::PAGE.max], &cases);
    let active = list["active"].as_u64().filter(|id| *id != 0);
    if active.is_some() {
        host.run("component.activate", json!({"component": 0}))?;
    }
    let drawn = render::render(&mut host, &items, names, by)?;
    if let Some(id) = active {
        let mut again = json!({"component": id});
        if let Some(occurrence) = list["active_path"].as_array().and_then(|p| p.last()) {
            again["occurrence"] = occurrence.clone();
        }
        host.run("component.activate", again)?;
    }
    if document.is_null() {
        document = json!({"next_id": store.next_id});
    }
    document[shown::RECORD_KEY] = shown::record(&drawn);
    host.run("storage.set", json!({"document": document}))?;
    let (command, params) = render::view_call_at(by);
    host.run(command, params)?;
    Ok(json!({"topic": topic.id, "shown": true, "host_calls": host.calls}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn names(host: &FakeHost) -> Vec<&str> {
        host.sketches.iter().map(|(_, n)| n.as_str()).collect()
    }

    #[test]
    fn every_page_draws_within_its_budgets() {
        for topic in topics::TOPICS {
            let page = (topic.page)();
            assert!(page.explanation.len() <= page::MAX_EXPLANATION_LINES, "{}", topic.id);
            for line in &page.explanation {
                assert!(line.chars().count() <= page::MAX_LINE_CHARS, "{}: {line} ({})", topic.id, line.chars().count());
            }
            let see_also: Vec<&str> = page.see_also.iter().map(|id| topics::find(id).unwrap().title).collect();
            let items = page::layout(topic.title, &page, &see_also);
            let chars: usize = items.iter().map(|i| if let page::Item::Text { text, .. } = i { text.chars().count() } else { 0 }).sum();
            assert!(chars <= page::TEXT_CHAR_BUDGET, "{}: {chars} characters", topic.id);
            for item in &items[1..] {
                let r = page::item_extent(item);
                assert!(page::PAGE.contains(&r), "{}: {item:?} leaves the page", topic.id);
            }
            // a case and a page already drawn: the run stays well under the manifest's 196 calls
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", &json!({})).unwrap();
            manual(&mut host, &json!({"topic": "limits"})).unwrap();
            host.calls.clear();
            let reply = manual(&mut host, &json!({"topic": topic.id})).unwrap();
            assert_eq!(reply["host_calls"], host.calls.len());
            assert!(host.calls.len() < 150, "{}: {} calls", topic.id, host.calls.len());
        }
    }

    #[test]
    fn a_run_draws_the_page_records_it_and_a_second_replaces_it() {
        let mut host = FakeHost::default();
        let reply = manual(&mut host, &json!({})).unwrap();
        assert_eq!((reply["topic"].as_str(), reply["shown"].as_bool()), (Some("start_here"), Some(true)));
        assert_eq!(names(&host)[..2], ["Manual Picture", "Manual Text"]);
        let recorded = host.document[shown::RECORD_KEY]["sketches"].as_array().unwrap().len();
        assert_eq!(recorded, host.sketches.len());
        assert_eq!(host.commands().last(), Some(&"view.apply"));
        // the document is one Create Case reads
        assert!(Store::read(&json!({"document": host.document})).is_ok());
        manual(&mut host, &json!({"topic": "vents"})).unwrap();
        // the vents page has three lines of explanation: five sketches, and only those
        assert_eq!(host.sketches.len(), 5);
        assert_eq!(host.document[shown::RECORD_KEY]["sketches"].as_array().unwrap().len(), 5);
        assert_eq!(host.all("timeline.delete").len(), 1);
        assert_eq!(names(&host)[..2], ["Manual Picture", "Manual Text"]);
    }

    #[test]
    fn close_leaves_the_design_as_it_was() {
        for before in [Value::Null, json!({"next_id": 3, "cases": {}})] {
            let mut host = FakeHost { document: before.clone(), ..FakeHost::default() };
            manual(&mut host, &json!({"topic": "openings"})).unwrap();
            let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
            assert_eq!(reply["removed"], true);
            assert!(host.sketches.is_empty());
            assert_eq!(host.document, before);
            assert_eq!(host.commands().last(), Some(&"view.home"));
            // closing again finds nothing, writes nothing and says so
            host.calls.clear();
            let reply = manual(&mut host, &json!({"topic": CLOSE})).unwrap();
            assert_eq!((reply["removed"].as_bool(), reply["message"].as_str()), (Some(false), Some(NO_PAGE_RECORDED)));
            assert_eq!(host.commands(), ["storage.get", "component.list", "document.inspect", "view.home"]);
        }
    }

    #[test]
    fn a_page_built_on_is_kept_and_named() {
        let mut host = FakeHost::default();
        manual(&mut host, &json!({})).unwrap();
        host.built_on.push(("Manual Picture".into(), "My Plate".into()));
        let before = (host.sketches.clone(), host.document.clone());
        for topic in ["vents", CLOSE] {
            let Err(EntryError::Refused(r)) = manual(&mut host, &json!({"topic": topic})) else { panic!("{topic}") };
            assert_eq!(r.field, "topic");
            assert!(r.message.contains("\"My Plate\" is built on its sketch \"Manual Picture\""), "{}", r.message);
            assert_eq!((host.sketches.clone(), host.document.clone()), before);
        }
    }

    #[test]
    fn a_page_goes_beside_the_cases_and_the_cases_keep_their_data() {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        let cases = host.document["cases"].clone();
        manual(&mut host, &json!({"topic": "printing"})).unwrap();
        let create = host.all("sketch.create")[0];
        let origin = [0, 1].map(|i| create["plane"]["origin"][i].as_f64().unwrap());
        assert_ne!(origin, [0.0, 0.0]);
        let store = Store::read(&json!({"document": host.document})).unwrap();
        let f = store.footprints()[0].1;
        let (min, max) = (page::PAGE.min, page::PAGE.max);
        let clear = origin[0] + min[0] >= f.x1 + MARGIN - 1e-6
            || origin[0] + max[0] <= f.x0 - MARGIN + 1e-6
            || origin[1] + min[1] >= f.y1 + MARGIN - 1e-6
            || origin[1] + max[1] <= f.y0 - MARGIN + 1e-6;
        assert!(clear, "{origin:?} {f:?}");
        assert_eq!(host.document["cases"], cases);
        // a case made after the page keeps the record, and Close then removes only the page
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        assert!(host.document[shown::RECORD_KEY].is_object());
        manual(&mut host, &json!({"topic": CLOSE})).unwrap();
        assert!(host.sketches.is_empty() && host.document[shown::RECORD_KEY].is_null() && host.document["cases"].as_object().unwrap().len() == 2);
    }

    #[test]
    fn the_page_is_drawn_in_the_design_and_the_active_component_comes_back() {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        host.depth = 1;
        manual(&mut host, &json!({"topic": "held"})).unwrap();
        let activations: Vec<&Value> = host.all("component.activate");
        assert_eq!(activations[activations.len() - 2], &json!({"component": 0}));
        assert_eq!(host.depth, 1);
    }

    #[test]
    fn an_unknown_topic_is_refused_before_any_call() {
        for params in [json!({"topic": "gears"}), json!({"topic": 3})] {
            let mut host = FakeHost::default();
            let Err(EntryError::Refused(r)) = manual(&mut host, &params) else { panic!("{params}") };
            assert_eq!(r.field, "topic");
            assert!(host.calls.is_empty());
        }
    }
}
