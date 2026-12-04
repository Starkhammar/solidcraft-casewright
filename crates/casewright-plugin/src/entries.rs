//! The plugin's entries, as SolidCraft calls them by name.

use crate::build;
use crate::host::{Host, HostError};
use crate::params::{read_case, tidy};
use crate::store::{Record, Store};
use case_math::field::POS_X;
use case_math::place::{free_place, BETWEEN};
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

/// The names of every body in the design, in whichever component.
fn body_names(host: &mut dyn Host) -> Result<Vec<String>, HostError> {
    let reply = host.run("component.list", json!({"compact": true, "bodies": true}))?;
    let components =
        reply["components"].as_array().ok_or_else(|| HostError::other(format!("component.list did not list the components: {reply}")))?;
    Ok(components
        .iter()
        .flat_map(|component| component["bodies"].as_array().into_iter().flatten())
        .filter_map(|body| body.as_str().map(str::to_string))
        .collect())
}

/// Create Case: a base and a cover, `<id> Base` and `<id> Cover`, in a component of their own.
/// Everything that can be refused is refused before the first host call, since a command
/// SolidCraft refuses ends the run and cannot be caught.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let asked = read_case(raw)?.settled()?;
    let mut store = Store::load(host)?;
    // An id whose body names other bodies have (the person's own, or a case's bodies renamed)
    // is passed over: a case's bodies are known by their names.
    let taken = body_names(host)?;
    let id = loop {
        let id = store.new_id();
        if !store.holds(&id) && !taken.contains(&build::base_name(&id)) && !taken.contains(&build::cover_name(&id)) {
            break id;
        }
    };
    // A place another case stands on is not built on: the new case moves along X.
    let (place, owner) = free_place(asked.footprint(), &store.footprints());
    let spec = asked.with(&POS_X, place.x0);
    let built = build::case(host, &id, &spec)?;
    store.insert(&id, &Record { spec: &spec, component: &built.component, base: &built.base, cover: &built.cover });
    store.save(host)?;

    let mut notes = spec.warnings();
    if let Some(owner) = owner {
        notes.insert(
            0,
            format!(
                "Case {owner} stands at the place asked for: this case was moved along X to X {} mm, {} mm clear of the other cases.",
                tidy(spec.pos_x()),
                tidy(BETWEEN)
            ),
        );
    }
    let mut reply = json!({
        "case": id,
        "component": built.component,
        "base": built.base,
        "cover": built.cover,
        "position": {"x": tidy(spec.pos_x()), "y": tidy(spec.pos_y())},
        "outside": {"length": tidy(spec.outside_length()), "width": tidy(spec.outside_width()), "height": tidy(spec.outside_height())},
        "volume_mm3": {"base": tidy(spec.base_volume()), "cover": tidy(spec.cover_volume())}
    });
    if !notes.is_empty() {
        reply["notes"] = json!(notes);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    fn created(host: &mut FakeHost, params: Value) -> Value {
        execute(host, "create", &params).unwrap()
    }

    #[test]
    fn create_replies_with_the_id_the_names_and_the_outside_size() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["case"], "c1");
        assert_eq!(reply["component"], "c1 Case 91 x 62 x 26.6");
        assert_eq!((&reply["base"], &reply["cover"]), (&json!("c1 Base"), &json!("c1 Cover")));
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 0.0}));
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 26.6}));
        assert!((reply["volume_mm3"]["base"].as_f64().unwrap() - 15905.4273).abs() < 1e-3);
        assert!((reply["volume_mm3"]["cover"].as_f64().unwrap() - 22245.863).abs() < 1e-3);
        assert!(reply.get("notes").is_none());
        assert_eq!(&host.commands()[..3], ["storage.get", "component.list", "component.create"]);
        assert_eq!(host.commands().last(), Some(&"storage.set"));
    }

    #[test]
    fn the_whole_specification_is_stored_under_the_case_s_id() {
        let mut host = FakeHost::default();
        created(&mut host, json!({"wall": 2.5, "board_screw": "M3"}));
        assert_eq!(host.document["next_id"], 2);
        let stored = &host.document["cases"]["c1"];
        assert_eq!(stored["spec"]["wall"], 2.5);
        assert_eq!(stored["spec"]["board_screw"], "M3");
        assert_eq!(stored["spec"]["board_length"], 85.0);
        assert_eq!(stored["spec"].as_object().unwrap().len(), 18);
        assert_eq!(
            (&stored["component"], &stored["base"], &stored["cover"]),
            (&json!("c1 Case 92 x 63 x 26.6"), &json!("c1 Base"), &json!("c1 Cover"))
        );
    }

    #[test]
    fn a_second_case_at_a_free_place_stays_there() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        let reply = created(&mut host, json!({"pos_y": 80}));
        assert_eq!((&reply["case"], &reply["base"]), (&json!("c2"), &json!("c2 Base")));
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 80.0}));
        assert!(reply.get("notes").is_none());
        assert_eq!(host.document["next_id"], 3);
    }

    #[test]
    fn a_case_asked_where_another_stands_moves_along_x_and_says_so() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["case"], "c2");
        assert_eq!(reply["position"], json!({"x": 101.0, "y": 0.0}));
        assert_eq!(
            reply["notes"],
            json!(["Case c1 stands at the place asked for: this case was moved along X to X 101 mm, 10 mm clear of the other cases."])
        );
        assert_eq!(host.feature("c2 Base Block")["corner"], json!(["101 mm", "0 mm", "0 mm"]));
        assert_eq!(host.document["cases"]["c2"]["spec"]["pos_x"], 101.0);
        // and a third goes past both
        let reply = created(&mut host, json!({"pos_x": 50}));
        assert_eq!(reply["position"]["x"], 202.0);
    }

    #[test]
    fn round_inside_corners_are_noted() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({"corner_radius": 8}));
        assert_eq!(
            reply["notes"],
            json!(["The inside corners are round (6 mm): a board with square corners does not fit; its corners need a radius of at least 2.59 mm, or more clearance."])
        );
    }

    #[test]
    fn a_refusal_makes_no_host_call() {
        for (params, message) in [
            (json!({"wall": 0.3}), "Wall 0.3 mm is too small: use 1.7 to 10 mm."),
            (
                json!({"corner_radius": 40}),
                "Outside corner radius 40 mm is too large for the 62 mm outside width: use 0, or 0.1 to 8.4 mm.",
            ),
            (json!({"corner_radius": 0.05}), "Outside corner radius 0.05 mm is too small: use 0, or 0.1 to 8.4 mm."),
            (json!({"board_screw": "M4"}), "Board screw M4 is not offered: use M2, M2.5 or M3."),
            (json!([1, 2]), "Create Case takes its values as an object of fields, such as {\"wall\": 2}."),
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

    /// The default makes 37 host calls; the heaviest case 41: a floor and a top of their own,
    /// round corners, and corner blocks of two boxes in all four corners. A run may make 256.
    #[test]
    fn the_heaviest_create_takes_41_host_calls() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        assert_eq!(host.calls.len(), 37);
        let mut host = FakeHost::default();
        created(&mut host, json!({"floor": 3, "top": 1, "hole_spacing_along": 78}));
        assert_eq!(host.features.iter().filter(|f| f.contains(" Web ")).count(), 8);
        assert_eq!(host.calls.len(), 41);
    }

    /// The person's own body is named `c1 Base`, another `c3 Cover`: the first case is c2, the
    /// next c4, and the ids passed over are not used later.
    #[test]
    fn an_id_whose_body_names_are_taken_is_passed_over() {
        let mut host = FakeHost { bodies: vec!["c1 Base".into(), "c3 Cover".into()], ..FakeHost::default() };
        let reply = created(&mut host, json!({}));
        assert_eq!((&reply["case"], &reply["base"], &reply["cover"]), (&json!("c2"), &json!("c2 Base"), &json!("c2 Cover")));
        let reply = created(&mut host, json!({"pos_y": 100}));
        assert_eq!((&reply["case"], &reply["cover"]), (&json!("c4"), &json!("c4 Cover")));
        assert_eq!(host.document["next_id"], 5);
    }

    /// The counter was set back (data edited, or copied from another design): a stored case's
    /// id is not given again.
    #[test]
    fn an_id_a_stored_case_has_is_passed_over() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        host.document["next_id"] = json!(1);
        host.bodies.clear();
        let reply = created(&mut host, json!({"pos_y": 100}));
        assert_eq!(reply["case"], "c2");
        assert!(host.document["cases"].get("c1").is_some());
    }

    #[test]
    fn values_are_rounded_to_a_hundredth_before_they_are_built() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({"wall": 2.0002, "floor": 1.9999996, "corner_radius": 2.000001}));
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 26.6}));
        // floor and wall are the same again: no floor of its own
        assert!(host.all("solid.offset_face").is_empty());
        assert_eq!(host.feature("c1 Base Corners")["radius"], "2 mm");
        assert_eq!(host.document["cases"]["c1"]["spec"]["wall"], 2.0);
    }
}
